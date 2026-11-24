//! The tasks and the news for the scripts, the ports of `ScriptTasks.cpp` and
//! `ScriptNews.cpp` (OpenXRay xrGame: GameTask_script.cpp, the task functions
//! of `script_game_object`, `CGameTaskManager`'s calls into the game,
//! `give_news` in script_game_object_script3.cpp, and `CActor::AddGameNews`).
//!
//! They are the data crate's tasks (`game::tasks`) with the games' functions as
//! their conditions, the map's spots as their locations and the actor's task
//! callback; the classes the scripts build tasks with (`CGameTask`,
//! `SGameTaskObjective` and the task constants); and `game_object`'s task
//! functions, with its `give_game_news` in each game's form, kept in the data
//! crate's news log.
//!
//! The PDA's task page and the HUD's message list over these come with the
//! game's UI.

use crate::alife::Arg;
use crate::engine::{Core, LogLevel};
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_objects::{ObjectHandle, this};
use crate::exports_planner::core;
use crate::ffi::*;
use crate::math::Frect;
use crate::state::{Lua, Stack, Value};
use crate::ui::CorePtr;
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::game::news::{GameNews, GameNewsType, NewsLog};
use noolith_data::game::tasks::{
    GameTask, NO_TASK_OBJECT, ROOT_OBJECTIVE, TaskHost, TaskManager, TaskObjective, TaskRef,
    TaskState, TaskType,
};
use noolith_data::text::from_game_bytes;
use noolith_data::ui::hud::HudExt;
use noolith_data::ui::pda::{
    FactionStateView, FactionWarView, MapSpot, PdaArticleEntry, PdaContactEntry, PdaLogEntry,
    PdaRankEntry, PdaSocView, PdaWndExt, TaskListEntry, TaskView,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ACTOR: u16 = 0;

/// The actor's tasks and the news, for an engine.
#[derive(Default)]
pub struct Tasks {
    loaded: Cell<bool>,
    manager: TaskManager,
    news: RefCell<NewsLog>,
}

/// `SGameTaskObjective`: one a script made on its own (with the task it named,
/// for its map location), or one of a task's (the task itself is its own
/// first).
#[derive(Clone)]
pub enum ObjectiveHandle {
    Own {
        objective: Rc<RefCell<TaskObjective>>,
        parent: Option<TaskRef>,
    },
    Of(TaskRef, u16),
}

impl ScriptClass for ObjectiveHandle {}

/// `CGameTask`, an `SGameTaskObjective` too: its own first objective.
pub struct TaskHandle {
    task: TaskRef,
    root: ObjectiveHandle,
}

impl TaskHandle {
    fn new(task: TaskRef) -> TaskHandle {
        TaskHandle {
            root: ObjectiveHandle::Of(task.clone(), ROOT_OBJECTIVE),
            task,
        }
    }
}

impl ScriptClass for TaskHandle {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<ObjectiveHandle>()).then_some(&self.root as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<ObjectiveHandle>()).then_some(&mut self.root as &mut dyn Any)
    }
}

/// `task`: the constants' class.
pub struct TaskConstants;

impl ScriptClass for TaskConstants {}

impl ObjectiveHandle {
    fn read<R>(&self, f: impl FnOnce(&TaskObjective) -> R) -> Option<R> {
        match self {
            ObjectiveHandle::Own { objective, .. } => objective.try_borrow().ok().map(|o| f(&o)),
            ObjectiveHandle::Of(task, idx) => task.try_borrow().ok().map(|t| f(t.objective(*idx))),
        }
    }

    fn write(&self, f: impl FnOnce(&mut TaskObjective)) {
        match self {
            ObjectiveHandle::Own { objective, .. } => {
                if let Ok(mut o) = objective.try_borrow_mut() {
                    f(&mut o);
                }
            }
            ObjectiveHandle::Of(task, idx) => {
                if let Ok(mut t) = task.try_borrow_mut() {
                    f(t.objective_mut(*idx));
                }
            }
        }
    }

    /// Returns the id of the task it is of, which a map location is told.
    fn task_id(&self) -> String {
        match self {
            ObjectiveHandle::Own { parent, .. } => parent
                .as_ref()
                .and_then(|task| task.try_borrow().ok().map(|t| t.id.clone()))
                .unwrap_or_default(),
            ObjectiveHandle::Of(task, _) => {
                task.try_borrow().map(|t| t.id.clone()).unwrap_or_default()
            }
        }
    }

    /// `TaskObjective::CreateMapLocation`.
    fn create_map_location(&self, host: &mut dyn TaskHost, on_load: bool) {
        if let ObjectiveHandle::Of(task, idx) = self {
            return GameTask::create_map_location(task, *idx, host, on_load);
        }
        let Some((location, object_id, hint)) =
            self.read(|o| (o.map_location.clone(), o.map_object_id, o.map_hint.clone()))
        else {
            return;
        };
        if object_id == NO_TASK_OBJECT || location.is_empty() {
            return;
        }
        if !on_load {
            host.add_map_location(&location, object_id, &hint, &self.task_id());
        }
        self.write(|o| o.on_map = true);
    }

    /// `TaskObjective::RemoveMapLocations`.
    fn remove_map_locations(&self, host: &mut dyn TaskHost, notify: bool) {
        if let ObjectiveHandle::Of(task, idx) = self {
            return GameTask::remove_map_locations(task, *idx, host, notify);
        }
        let Some((on_map, location, object_id)) =
            self.read(|o| (o.on_map, o.map_location.clone(), o.map_object_id))
        else {
            return;
        };
        if on_map && !notify {
            host.remove_map_location(&location, object_id);
        }
        self.write(|o| {
            o.map_location.clear();
            o.on_map = false;
            o.map_object_id = NO_TASK_OBJECT;
        });
    }

    /// `TaskObjective::ChangeMapLocation`.
    fn change_map_location(&self, host: &mut dyn TaskHost, location: &str, object_id: u16) {
        if let ObjectiveHandle::Of(task, idx) = self {
            return GameTask::change_map_location(task, *idx, host, location, object_id);
        }
        self.remove_map_locations(host, false);
        self.write(|o| {
            o.map_location = location.to_string();
            o.map_object_id = object_id;
            o.state = TaskState::IN_PROGRESS;
        });
        self.create_map_location(host, false);
    }
}

/// The tasks ask the game and its scripts through this.
struct ScriptHost<'a> {
    core: &'a Core,
}

impl ScriptHost<'_> {
    /// Calls the function "namespace.name"(task id, objective idx), and gives `read`
    /// the stack with its one result on top. Returns `None` if there is no such
    /// function or it failed, both told to the log.
    fn call_function<R>(
        &self,
        name: &str,
        task_id: &str,
        objective_idx: u16,
        read: impl FnOnce(*mut lua_State) -> R,
    ) -> Option<R> {
        let core = self.core;
        let l = core.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            if !core.function_object(name, LUA_TFUNCTION) {
                core.log(
                    LogLevel::Error,
                    &format!("Cannot find script function [{name}] described in task [{task_id}]"),
                );
                lua_settop(l, top);
                return None;
            }
            core.push_argument(&Arg::Text(task_id));
            core.push_argument(&Arg::Number(f64::from(objective_idx)));
            if lua_pcall(l, 2, 1, top + 1) != 0 {
                let message = Stack { l }.string_lenient(-1);
                lua_settop(l, top);
                core.log(
                    LogLevel::Error,
                    &format!("{name} (task [{task_id}]): {message}"),
                );
                return None;
            }
            let result = read(l);
            lua_settop(l, top);
            Some(result)
        }
    }
}

impl TaskHost for ScriptHost<'_> {
    fn game_time(&mut self) -> u64 {
        self.core.host().game_time()
    }

    fn has_info(&mut self, info: &str) -> bool {
        self.core
            .alife()
            .is_some_and(|alife| alife.has_info(ACTOR, info))
    }

    fn give_info(&mut self, info: &str) {
        self.core.transfer_info_portion(ACTOR, info, true);
    }

    fn check(&mut self, function: &str, task_id: &str, objective_idx: u16) -> bool {
        // Nothing is no, and anything but a boolean is yes.
        // SAFETY: `l` is the engine's state, with the function's result on top.
        self.call_function(function, task_id, objective_idx, |l| unsafe {
            match lua_type(l, -1) {
                LUA_TNIL => false,
                LUA_TBOOLEAN => lua_toboolean(l, -1) != 0,
                _ => true,
            }
        })
        .unwrap_or(false)
    }

    fn call(&mut self, function: &str, task_id: &str, objective_idx: u16) {
        self.call_function(function, task_id, objective_idx, |_| ());
    }

    fn add_map_location(&mut self, kind: &str, object_id: u16, hint: &str, _task_id: &str) {
        let mut spots = self.core.map_spots().borrow_mut();
        let spot = spots
            .entry(object_id)
            .or_default()
            .entry(kind.to_string())
            .or_default();
        spot.count = spot.count.wrapping_add(1);
        if !hint.is_empty() {
            spot.hint = hint.to_string();
        }
        spot.serializable = true;
    }

    fn remove_map_location(&mut self, kind: &str, object_id: u16) {
        let mut spots = self.core.map_spots().borrow_mut();
        let Some(object) = spots.get_mut(&object_id) else {
            return;
        };
        let Some(spot) = object.get_mut(kind) else {
            return;
        };
        if spot.count <= 1 {
            object.remove(kind);
        } else {
            spot.count -= 1;
        }
        if object.is_empty() {
            spots.remove(&object_id);
        }
    }

    fn state_changed(&mut self, task: &TaskRef, objective: Option<u16>, state: TaskState) {
        let core = self.core;
        let Some(actor) = core.find_object(ACTOR) else {
            return;
        };
        let callback = core.script_callback_id("task_state");
        if callback < 0 {
            return;
        }
        let push_task = || push_or_nil(core, TaskHandle::new(task.clone()));
        match objective {
            Some(place) => {
                let push_objective = || push_or_nil(core, ObjectiveHandle::Of(task.clone(), place));
                core.object_callback(
                    &actor,
                    callback,
                    &[
                        Arg::Push(&push_task),
                        Arg::Push(&push_objective),
                        Arg::Number(f64::from(state.0)),
                    ],
                );
            }
            None => core.object_callback(
                &actor,
                callback,
                &[Arg::Push(&push_task), Arg::Number(f64::from(state.0))],
            ),
        }
    }

    fn story_object(&mut self, story_name: &str) -> u16 {
        // The scripts' `story_ids` table gives the number, and the simulator the
        // object.
        let Some(alife) = self.core.alife() else {
            return NO_TASK_OBJECT;
        };
        let l = self.core.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let number = unsafe {
            let top = lua_gettop(l);
            lua_getglobal(l, c"story_ids".as_ptr());
            let kind = lua_type(l, -1);
            let mut number = None;
            if kind == LUA_TTABLE || kind == LUA_TUSERDATA {
                lua_pushcclosure(l, field_of, 0);
                lua_pushvalue(l, -2);
                self.core.push_argument(&Arg::Text(story_name));
                if lua_pcall(l, 2, 1, 0) == 0 && lua_type(l, -1) == LUA_TNUMBER {
                    number = Some(f64_to_i32(lua_tonumber(l, -1)) as u32);
                }
            }
            lua_settop(l, top);
            number
        };
        number
            .and_then(|number| alife.story_object(number))
            .map_or(NO_TASK_OBJECT, |object| object.borrow().id)
    }

    fn error(&mut self, message: &str) {
        self.core.log(LogLevel::Error, message);
    }
}

/// `table[name]` for a protected call.
unsafe extern "C-unwind" fn field_of(l: *mut lua_State) -> std::ffi::c_int {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_gettable(l, 1);
        1
    }
}

fn push_or_nil<T: ScriptClass>(core: &Core, value: T) {
    let mut stack = Stack { l: core.state() };
    if stack.push_object(value).is_err() {
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe { lua_pushnil(core.state()) };
    }
}

impl Core {
    /// Returns the actor's tasks (`CGameTaskManager`), with their definitions read
    /// when first needed.
    pub fn tasks(&self) -> &TaskManager {
        if !self.tasks.loaded.replace(true) {
            let read = |file: &str| {
                self.host()
                    .read_file(&format!(
                        "{}/{}",
                        self.config_dir(),
                        file.replace('\\', "/")
                    ))
                    .map(|bytes| from_game_bytes(&bytes))
            };
            self.tasks.manager.load_definitions(&read);
        }
        &self.tasks.manager
    }

    /// Gives the actor a task of the game's definitions (`CActor::AddGameTask`).
    /// Returns false if there is none or the actor has had it.
    pub fn give_task(&self, id: &str, time_to_complete_seconds: u32) -> bool {
        let given = self.tasks().give_by_id(
            &mut ScriptHost { core: self },
            id,
            time_to_complete_seconds,
            true,
            0,
        );
        if let Some(task) = &given {
            let art_id = task.borrow().root.article_id.clone();
            if !art_id.is_empty() {
                self.unlock_article(&art_id);
            }
        }
        given.is_some()
    }

    /// Runs the frame of the tasks: every one in progress is checked.
    pub fn update_tasks(&self) {
        let manager = self.tasks();
        manager.update(&mut ScriptHost { core: self });

        // The PDA's task page: the active tasks, and the map's locations where their
        // objects are.
        let Some(game) = self.active_game_ui().filter(|_| self.has_game_ui()) else {
            return;
        };
        let Some(pda) = game.get_pda() else { return };
        manager.allow_multiple_tasks(pda.has_secondary_task_item());
        {
            // The key that shows the active tasks over the screen.
            let text = |kind: TaskType| {
                manager
                    .active_task(kind)
                    .map(|task| {
                        (
                            task.borrow().root.title.clone(),
                            task.borrow().root.description.clone(),
                        )
                    })
                    .unwrap_or_default()
            };
            let (story, extra) = (text(TaskType::STORYLINE), text(TaskType::ADDITIONAL));
            game.set_active_task_texts(&story.0, &story.1, &extra.0, &extra.1);
        }
        if pda.pda().on_select_task.borrow().is_none() {
            let c_sel = CorePtr::new(self);
            *pda.pda().on_select_task.borrow_mut() = Some(Rc::new(move |task_id: &str| {
                let Some(core) = c_sel.upgrade() else { return };
                let found = core
                    .tasks()
                    .tasks()
                    .into_iter()
                    .find(|t| t.borrow().id == task_id);
                if let Some(task) = found {
                    core.tasks().set_active_task(&task);
                }
            }));
        }
        let mut spots = Vec::new();
        let mut contacts = 0u32;
        if let Some(simulator) = self.alife() {
            for (id, kinds) in self.map_spots().borrow().iter() {
                let Some(object) = simulator.object(*id) else {
                    continue;
                };
                let (vertex, x, z) = {
                    let o = object.borrow();
                    (o.game_vertex_id, o.position.x, o.position.z)
                };
                let level = simulator.level_name(self, simulator.level_of_vertex(self, vertex));
                if level.is_empty() {
                    continue;
                }
                for (kind, spot) in kinds {
                    spots.push(MapSpot {
                        kind: kind.clone(),
                        level: level.clone(),
                        x,
                        z,
                        hint: spot.hint.clone(),
                    });
                }
            }
            if let Some(actor_obj) = self.find_object(ACTOR) {
                let apos = actor_obj.borrow().position();
                for (&id, obj) in self.objects.borrow().iter() {
                    if id == ACTOR {
                        continue;
                    }
                    let Some(sobj) = simulator.object(id) else {
                        continue;
                    };
                    let is_stalker = {
                        let s = sobj.borrow();
                        s.kind.is_trader()
                            && s.kind != crate::server_objects::Kind::Trader
                            && s.alive()
                    };
                    if !is_stalker {
                        continue;
                    }
                    if let Ok(o) = obj.try_borrow()
                        && o.position().distance_to_sqr(apos) <= 50.0 * 50.0
                    {
                        contacts += 1;
                    }
                }
            }
        }
        if let Some(hud) = game.get_hud() {
            hud.set_minimap_state(self.host().game_time(), contacts, spots.clone());
        }
        if !game.is_pda_shown() {
            return;
        }
        let active_story = manager
            .active_task(TaskType::STORYLINE)
            .map(|t| t.borrow().id.clone());
        let active_extra = manager
            .active_task(TaskType::ADDITIONAL)
            .map(|t| t.borrow().id.clone());
        let entries: Vec<TaskListEntry> = manager
            .tasks()
            .into_iter()
            .filter_map(|task| {
                let t = task.borrow();
                if t.root.state != TaskState::IN_PROGRESS {
                    return None;
                }
                let active = active_story.as_deref() == Some(t.id.as_str())
                    || active_extra.as_deref() == Some(t.id.as_str());
                Some(TaskListEntry {
                    id: t.id.clone(),
                    title: t.root.title.clone(),
                    icon: t.root.icon_texture.clone(),
                    active,
                })
            })
            .collect();
        pda.set_secondary_tasks(&entries);
        let view = |kind: TaskType| match manager.active_task(kind) {
            Some(task) => {
                let t = task.borrow();
                TaskView {
                    has: true,
                    title: t.root.title.clone(),
                    icon: t.root.icon_texture.clone(),
                }
            }
            None => TaskView::default(),
        };
        pda.set_active_tasks(&view(TaskType::STORYLINE), &view(TaskType::ADDITIONAL));
        pda.set_map_spots(spots);
        let logs: Vec<PdaLogEntry> = self
            .news()
            .borrow()
            .all()
            .iter()
            .map(|n| PdaLogEntry {
                time_ms: n.receive_time,
                caption: n.caption.clone(),
                text: n.text.clone(),
                texture: n.texture.clone(),
                texture_rect: n.texture_rect,
                talk: n.kind == GameNewsType::Talk,
            })
            .collect();
        pda.set_log_entries(&logs);
        if pda.pda().is_soc_mode() {
            let soc_view = self.build_soc_pda_view(manager);
            pda.set_soc_view(&soc_view);
        }
        if pda.has_fraction_war() {
            let now_ms = self.host().time_global();
            let last_ms = self.ui_state.last_faction_war_ms.get();
            if last_ms == 0 || now_ms.wrapping_sub(last_ms) >= 2500 {
                self.ui_state.last_faction_war_ms.set(now_ms.max(1));
                if let Some(fw) = self.query_faction_war() {
                    pda.set_faction_war(&fw);
                }
            }
        }
    }

    fn build_soc_pda_view(&self, manager: &TaskManager) -> PdaSocView {
        let tasks: Vec<(String, String, u32)> = manager
            .tasks()
            .into_iter()
            .map(|t| {
                let t = t.borrow();
                (t.id.clone(), t.root.title.clone(), t.root.state.0)
            })
            .collect();
        let articles: Vec<PdaArticleEntry> = self
            .unlocked_articles
            .borrow()
            .iter()
            .filter_map(|id| self.find_article(id))
            .map(|a| PdaArticleEntry {
                id: a.id,
                name: a.name,
                group: a.group,
                text: a.text,
                journal: a.kind == noolith_data::game::dialog::ArticleType::Journal,
            })
            .collect();
        let mut contacts = Vec::new();
        let mut rankings = Vec::new();
        if let Some(sim) = self.alife() {
            let max_d2 = sim.switch_distance().powi(2);
            if let Some(actor_obj) = self.find_object(ACTOR) {
                let apos = actor_obj.borrow().position();
                for (&id, obj) in self.objects.borrow().iter() {
                    if id == ACTOR {
                        continue;
                    }
                    let Some(sobj) = sim.object(id) else {
                        continue;
                    };
                    let (ok, name, comm_idx, rank_pts) = {
                        let s = sobj.borrow();
                        (
                            s.kind.is_trader()
                                && s.kind != crate::server_objects::Kind::Trader
                                && s.alive(),
                            s.trader.character_name.clone(),
                            s.trader.community_index,
                            s.trader.rank,
                        )
                    };
                    if !ok
                        || obj
                            .try_borrow()
                            .ok()
                            .is_none_or(|o| o.position().distance_to_sqr(apos) > max_d2)
                    {
                        continue;
                    }
                    let community = if comm_idx < 0 {
                        String::new()
                    } else {
                        sim.with_communities(self, |t| t.name(comm_idx).to_string())
                    };
                    let rank = match rank_pts {
                        ..300 => "novice",
                        300..600 => "experienced",
                        600..900 => "veteran",
                        _ => "master",
                    }
                    .to_string();
                    let gw = sim.general_goodwill(self, id, ACTOR);
                    let relation = if gw >= 1000 {
                        "friend"
                    } else if gw <= -1000 {
                        "enemy"
                    } else {
                        "neutral"
                    }
                    .to_string();
                    contacts.push(PdaContactEntry {
                        name,
                        community,
                        rank,
                        relation,
                    });
                }
            }
            let mut rows: Vec<(i32, bool, String)> = self
                .ranking
                .borrow()
                .iter()
                .copied()
                .chain(std::iter::once(ACTOR))
                .filter_map(|id| {
                    let sobj = sim.object(id)?;
                    let s = sobj.borrow();
                    if !s.kind.is_trader() {
                        return None;
                    }
                    Some((s.trader.rank, id == ACTOR, s.trader.character_name.clone()))
                })
                .collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            rows.dedup_by(|a, b| a.1 && b.1);
            for (idx, (pts, is_actor, name)) in rows.iter().enumerate() {
                if idx < 20 || *is_actor {
                    rankings.push(PdaRankEntry {
                        pos: idx + 1,
                        name: name.clone(),
                        points: *pts,
                        is_actor: *is_actor,
                    });
                }
            }
        }
        let stats_map = self.actor_statistics.borrow();
        let sum_sec = |sec: &str| -> i32 {
            stats_map
                .get(sec)
                .map_or(0, |m| m.values().map(|(_, pts)| *pts).sum())
        };
        let total_pts: i32 = stats_map
            .values()
            .flat_map(|m| m.values().map(|(_, pts)| *pts))
            .sum();
        let stats = [
            ("st_pda_stalker_kills".to_string(), sum_sec("stalkerkills")),
            ("st_pda_monster_kills".to_string(), sum_sec("monsterkills")),
            ("st_pda_quest_complete".to_string(), sum_sec("quests")),
            ("st_pda_total".to_string(), total_pts),
        ];
        let stat_details: Vec<(String, i32, i32)> = stats_map
            .values()
            .flat_map(|m| m.iter().map(|(k, (c, p))| (k.clone(), *c, *p)))
            .collect();
        PdaSocView {
            tasks,
            articles,
            contacts,
            rankings,
            stats,
            stat_details,
        }
    }

    /// Queries Clear Sky's `pda.fill_faction_state`, `pda.get_max_*`, and
    /// `pda.get_stat(0..8)` into a `FactionWarView`.
    pub fn query_faction_war(&self) -> Option<FactionWarView> {
        let l = self.state();
        // SAFETY: `l` is the engine's own Lua state.
        let has_fill = unsafe {
            let top = lua_gettop(l);
            let ok = self.function_object("pda.fill_faction_state", LUA_TFUNCTION);
            lua_settop(l, top);
            ok
        };
        if !has_fill {
            return None;
        }
        let fill = |faction_id: &str| -> Option<FactionStateView> {
            let rc = Rc::new(RefCell::new(FactionStateView {
                faction_id: faction_id.to_string(),
                ..FactionStateView::default()
            }));
            // SAFETY: `l` is the engine's own Lua state.
            let ok = unsafe {
                let top = lua_gettop(l);
                let pushed = if self.function_object("pda.fill_faction_state", LUA_TFUNCTION) {
                    let mut st = Stack { l };
                    st.push_object(crate::exports_ui::ScriptFactionState(rc.clone()))
                        .is_ok()
                        && lua_pcall(l, 1, 0, 0) == 0
                } else {
                    false
                };
                lua_settop(l, top);
                pushed
            };
            ok.then(|| rc.borrow().clone())
        };
        let call_num = |func: &str| -> f32 {
            // SAFETY: `l` is the engine's own Lua state.
            unsafe {
                let top = lua_gettop(l);
                let mut v = 1.0f32;
                if self.function_object(func, LUA_TFUNCTION) && lua_pcall(l, 0, 1, 0) == 0 {
                    v = lua_tonumber(l, -1) as f32;
                }
                lua_settop(l, top);
                v
            }
        };
        let raw_comm = self.alife().map_or_else(String::new, |alife| {
            let idx = alife.community_of(ACTOR);
            if idx < 0 {
                String::new()
            } else {
                alife.with_communities(self, |t| t.name(idx).to_string())
            }
        });
        let stripped = raw_comm.strip_prefix("actor_").unwrap_or(raw_comm.as_str());
        let our_id = match stripped {
            "csky" | "stalker" | "bandit" | "dolg" | "freedom" => stripped,
            _ => "actor",
        };
        let enemy_id = match our_id {
            "csky" => Some("renegade"),
            "stalker" => Some("bandit"),
            "bandit" => Some("stalker"),
            "dolg" => Some("freedom"),
            "freedom" => Some("dolg"),
            _ => None,
        };
        let our = fill(our_id).unwrap_or_default();
        let enemy = enemy_id.and_then(fill);
        let mut ranking_factions: Vec<FactionStateView> =
            ["stalker", "bandit", "csky", "dolg", "freedom", "renegade"]
                .into_iter()
                .filter_map(fill)
                .collect();
        ranking_factions.sort_by(|a, b| b.power.total_cmp(&a.power));
        let mut stats: [String; 9] = Default::default();
        let game_ms = self.host().game_time();
        let total_secs = (game_ms / 1000) % (100 * 3600);
        stats[0] = format!(
            "{:02}:{:02}:{:02}",
            total_secs / 3600,
            (total_secs / 60) % 60,
            total_secs % 60
        );
        for (idx, slot) in stats.iter_mut().enumerate().skip(1) {
            // SAFETY: `l` is the engine's own Lua state.
            unsafe {
                let top = lua_gettop(l);
                if self.function_object("pda.get_stat", LUA_TFUNCTION) {
                    lua_pushnumber(l, idx as f64);
                    if lua_pcall(l, 1, 1, 0) == 0 {
                        *slot = Stack { l }.string_lenient(-1);
                    }
                }
                lua_settop(l, top);
            }
        }
        Some(FactionWarView {
            our,
            enemy,
            max_member_count: call_num("pda.get_max_member_count"),
            max_resource: call_num("pda.get_max_resource"),
            max_power: call_num("pda.get_max_power"),
            ranking_factions,
            stats,
        })
    }

    /// Returns the news (the HUD's message list and the PDA's log).
    pub fn news(&self) -> &RefCell<NewsLog> {
        &self.tasks.news
    }

    /// Runs the frame of the news: what was given with a delay comes when its time
    /// has.
    pub fn update_news(&self) {
        let (time_global, game_time) = (self.host().time_global(), self.host().game_time());
        self.tasks.news.borrow_mut().update(time_global, game_time);
        // `CActor::AddGameNews`: onto the HUD's message list, once the game's UI is up
        // to show it.
        if self.is_game_ui_active() && self.has_game_ui() {
            let fresh = self.tasks.news.borrow_mut().take_new();
            let game = self.game_ui();
            for news in &fresh {
                game.add_news(news);
            }
        }
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn objective_of(stack: &Stack) -> Result<ObjectiveHandle, String> {
    stack.with(1, ObjectiveHandle::clone).map_err(q)
}

fn task_of(stack: &Stack, index: i32) -> Result<TaskRef, String> {
    stack
        .with(index, |h: &TaskHandle| h.task.clone())
        .map_err(q)
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

fn text(stack: &mut Stack, value: String) -> Result<i32, String> {
    stack.push(&Value::Str(value));
    Ok(1)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// A text of the objective's, read and set.
macro_rules! reads {
    ($field:ident) => {
        f!(|s| {
            let value = objective_of(s)?.read(|o| o.$field.clone()).ok_or(QUIET)?;
            text(s, value)
        })
    };
}
macro_rules! sets {
    ($field:ident) => {
        f!(|s| {
            let value = s.string_lenient(2);
            objective_of(s)?.write(|o| o.$field = value);
            Ok(0)
        })
    };
}
/// One more of a list of the objective's (an info portion, a function).
macro_rules! adds {
    ($field:ident) => {
        f!(|s| {
            let value = s.string_lenient(2);
            objective_of(s)?.write(|o| o.$field.push(value));
            Ok(0)
        })
    };
}

/// `SGameTaskObjective`'s members, which `CGameTask` has too.
fn objective_members<T: ScriptClass>(class: ClassBuilder<'_, T>) -> ClassBuilder<'_, T> {
    class
        .function(
            "get_idx",
            f!(|s| {
                let v = objective_of(s)?.read(|o| o.idx).ok_or(QUIET)?;
                number(s, f64::from(v))
            }),
        )
        .function("get_title", reads!(title))
        .function("set_title", sets!(title))
        .function("get_description", reads!(description))
        .function("set_description", sets!(description))
        .function("set_article_id", sets!(article_id))
        .function("set_article_key", sets!(article_key))
        .function("get_icon_name", reads!(icon_texture))
        .function("set_icon_name", sets!(icon_texture))
        .function(
            "get_state",
            f!(|s| {
                let v = objective_of(s)?.read(|o| o.state.0 as i32).ok_or(QUIET)?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "get_type",
            f!(|s| {
                let v = objective_of(s)?.read(|o| o.kind.0 as i32).ok_or(QUIET)?;
                number(s, f64::from(v))
            }),
        )
        .function(
            "set_type",
            f!(|s| {
                let kind = f64_to_i32(s.number_lenient(2)) as u32;
                objective_of(s)?.write(|o| o.kind = TaskType(kind));
                Ok(0)
            }),
        )
        .function("get_map_location", reads!(map_location))
        .function(
            "get_map_object_id",
            f!(|s| {
                let v = objective_of(s)?.read(|o| o.map_object_id).ok_or(QUIET)?;
                number(s, f64::from(v))
            }),
        )
        .function("set_map_hint", sets!(map_hint))
        .function("set_map_location", sets!(map_location))
        .function(
            "set_map_object_id",
            f!(|s| {
                let id = f64_to_i32(s.number_lenient(2)) as u16;
                objective_of(s)?.write(|o| o.map_object_id = id);
                Ok(0)
            }),
        )
        // Shadow of Chernobyl's name for it.
        .function(
            "set_object_id",
            f!(|s| {
                let id = f64_to_i32(s.number_lenient(2)) as u16;
                objective_of(s)?.write(|o| o.map_object_id = id);
                Ok(0)
            }),
        )
        .property(
            "def_ml_enabled",
            f!(|s| {
                let v = objective_of(s)?
                    .read(|o| o.def_location_enabled)
                    .ok_or(QUIET)?;
                s.push_bool(v);
                Ok(1)
            }),
            Some(f!(|s| {
                let v = s.boolean(2);
                objective_of(s)?.write(|o| o.def_location_enabled = v);
                Ok(0)
            })),
        )
        .function(
            "remove_map_locations",
            f!(|s| {
                let (core, objective) = (core(s)?, objective_of(s)?);
                core.tasks();
                objective.remove_map_locations(&mut ScriptHost { core }, s.boolean(2));
                Ok(0)
            }),
        )
        .function(
            "change_map_location",
            f!(|s| {
                let (core, objective) = (core(s)?, objective_of(s)?);
                core.tasks();
                objective.change_map_location(
                    &mut ScriptHost { core },
                    &s.string_lenient(2),
                    f64_to_i32(s.number_lenient(3)) as u16,
                );
                Ok(0)
            }),
        )
        .function(
            "create_map_location",
            f!(|s| {
                let (core, objective) = (core(s)?, objective_of(s)?);
                core.tasks();
                objective.create_map_location(&mut ScriptHost { core }, s.boolean(2));
                Ok(0)
            }),
        )
        .function("add_complete_info", adds!(complete_infos))
        .function("add_complete_func", adds!(complete_functions))
        .function("add_on_complete_info", adds!(infos_on_complete))
        .function("add_on_complete_func", adds!(functions_on_complete))
        .function("add_fail_info", adds!(fail_infos))
        .function("add_fail_func", adds!(fail_functions))
        .function("add_on_fail_info", adds!(infos_on_fail))
        .function("add_on_fail_func", adds!(functions_on_fail))
}

/// Registers `task`, `SGameTaskObjective` and `CGameTask` (`ExportTasks`'s
/// classes).
pub fn register_tasks(lua: &mut Lua) -> Result<(), String> {
    lua.class::<TaskConstants>("task")
        .constant("fail", f64::from(TaskState::FAIL.0))
        .constant("in_progress", f64::from(TaskState::IN_PROGRESS.0))
        .constant("completed", f64::from(TaskState::COMPLETED.0))
        .constant("task_dummy", f64::from(TaskState::DUMMY.0))
        .constant("storyline", f64::from(TaskType::STORYLINE.0))
        .constant("additional", f64::from(TaskType::ADDITIONAL.0))
        .constant("insignificant", f64::from(TaskType::INSIGNIFICANT.0))
        .register()?;
    // `SGameTaskObjective(task, idx)`.
    objective_members(
        lua.class::<ObjectiveHandle>("SGameTaskObjective")
            .constructor(|s| {
                let parent = s.with(2, |h: &TaskHandle| h.task.clone()).ok();
                Ok(ObjectiveHandle::Own {
                    objective: Rc::new(RefCell::new(TaskObjective::new(f64_to_i32(
                        s.number_lenient(3),
                    )))),
                    parent,
                })
            }),
    )
    .register()?;
    objective_members(
        lua.class::<TaskHandle>("CGameTask")
            .base::<ObjectiveHandle>()
            .constructor(|_| Ok(TaskHandle::new(GameTask::new_ref()))),
    )
    // `CGameTask::Load`: filled from the game's definitions.
    .function(
        "load",
        f!(|s| {
            let (core, task) = (core(s)?, task_of(s, 1)?);
            let id = s.string_lenient(2);
            // A copy while it is read, as the host is asked.
            let mut loaded = task.try_borrow().map_err(q)?.clone();
            core.tasks()
                .load_task(&mut ScriptHost { core }, &mut loaded, &id);
            *task.try_borrow_mut().map_err(q)? = loaded;
            Ok(0)
        }),
    )
    .function(
        "get_id",
        f!(|s| {
            let id = task_of(s, 1)?.try_borrow().map_err(q)?.id.clone();
            text(s, id)
        }),
    )
    .function(
        "set_id",
        f!(|s| {
            let id = s.string_lenient(2);
            task_of(s, 1)?.try_borrow_mut().map_err(q)?.id = id;
            Ok(0)
        }),
    )
    .function(
        "get_priority",
        f!(|s| {
            let v = task_of(s, 1)?.try_borrow().map_err(q)?.priority as i32;
            number(s, f64::from(v))
        }),
    )
    .function(
        "set_priority",
        f!(|s| {
            let v = f64_to_i32(s.number_lenient(2)) as u32;
            task_of(s, 1)?.try_borrow_mut().map_err(q)?.priority = v;
            Ok(0)
        }),
    )
    .function(
        "add_objective",
        f!(|s| {
            let task = task_of(s, 1)?;
            let Ok(objective) = s.with(2, ObjectiveHandle::clone) else {
                return Ok(0);
            };
            if let Some(copy) = objective.read(TaskObjective::clone) {
                task.try_borrow_mut().map_err(q)?.add_objective(&copy);
            }
            Ok(0)
        }),
    )
    .function(
        "get_objective",
        f!(|s| {
            let task = task_of(s, 1)?;
            s.push_object(ObjectiveHandle::Of(
                task,
                f64_to_i32(s.number_lenient(2)) as u16,
            ))?;
            Ok(1)
        }),
    )
    // `get_objectives_cnt([without the task itself])`.
    .function(
        "get_objectives_cnt",
        f!(|s| {
            let count = task_of(s, 1)?
                .try_borrow()
                .map_err(q)?
                .objective_count(s.top() >= 2 && s.boolean(2));
            number(s, f64::from(count))
        }),
    )
    .register()
}

/// `give_game_news`'s forms: Shadow of Chernobyl's (text, texture, rect, delay,
/// show time), with the icon's rectangle as x, y, width and height, and Clear
/// Sky's and Call of Pripyat's (caption, text, texture, delay, show time[,
/// type]).
fn give_game_news(stack: &mut Stack) -> Result<i32, String> {
    let core = core(stack)?;
    this(stack)?;
    let mut news = GameNews::default();
    let (delay, show_time, shadow_of_chernobyl);
    if let Ok(rect) = stack.get::<Frect>(4) {
        news.text = stack.string_lenient(2);
        news.texture = stack.string_lenient(3);
        news.texture_rect = [rect.x1, rect.y1, rect.x1 + rect.x2, rect.y1 + rect.y2];
        (delay, show_time, shadow_of_chernobyl) = (
            f64_to_i32(stack.number_lenient(5)),
            f64_to_i32(stack.number_lenient(6)),
            true,
        );
    } else {
        news.caption = stack.string_lenient(2);
        news.text = stack.string_lenient(3);
        news.texture = stack.string_lenient(4);
        (delay, show_time, shadow_of_chernobyl) = (
            f64_to_i32(stack.number_lenient(5)),
            f64_to_i32(stack.number_lenient(6)),
            false,
        );
        if stack.top() >= 7 && f64_to_i32(stack.number_lenient(7)) == 1 {
            news.kind = GameNewsType::Talk;
        }
    }
    if show_time != 0 {
        news.show_time = show_time;
    }
    if delay == 0 {
        core.news().borrow_mut().add(news, core.host().game_time());
    } else {
        core.news()
            .borrow_mut()
            .add_deferred(news, delay as u32, core.host().time_global());
    }
    if shadow_of_chernobyl {
        stack.push_bool(true);
        return Ok(1);
    }
    Ok(0)
}

/// Adds the task and news functions to `game_object` (`ExportTasks`,
/// `ExportNews`).
pub(crate) fn add_tasks(class: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    class
        // `give_task(task, time to complete, check existing[, timer])`: the task the
        // scripts made is the manager's from here on, and they go on using it.
        .function(
            "give_task",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let Ok(task) = task_of(s, 2) else {
                    return Ok(0);
                };
                let art_id = task.borrow().root.article_id.clone();
                let raw_ttc = f64_to_u32(s.number_lenient(3));
                // SoC calls 3-arg `give_task(task, time_ms, check_existing)` (`top == 4`),
                // whereas CS/CoP call 4-arg `give_task(task, secs, check_existing, timer)`.
                let (time_to_complete, timer) = if s.top() == 4 {
                    (raw_ttc / 1000, 0)
                } else {
                    (
                        raw_ttc,
                        if s.top() >= 5 {
                            f64_to_u32(s.number_lenient(5))
                        } else {
                            0
                        },
                    )
                };
                if core
                    .tasks()
                    .give(&mut ScriptHost { core }, task, time_to_complete, timer)
                    .is_some()
                    && !art_id.is_empty()
                {
                    core.unlock_article(&art_id);
                }
                Ok(0)
            }),
        )
        .function(
            "get_task",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                match core.tasks().has(&s.string_lenient(2), s.boolean(3)) {
                    Some(task) => s.push_object(TaskHandle::new(task))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "set_active_task",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                if let Ok(task) = task_of(s, 2) {
                    core.tasks().set_active_task(&task);
                }
                Ok(0)
            }),
        )
        .function(
            "is_active_task",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let active = task_of(s, 2).is_ok_and(|task| {
                    [
                        TaskType::STORYLINE,
                        TaskType::ADDITIONAL,
                        TaskType::INSIGNIFICANT,
                    ]
                    .into_iter()
                    .any(|kind| {
                        core.tasks()
                            .active_task(kind)
                            .is_some_and(|active| Rc::ptr_eq(&active, &task))
                    })
                });
                s.push_bool(active);
                Ok(1)
            }),
        )
        // `get_task_state(id[, objective])`.
        .function(
            "get_task_state",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let (id, objective) = (
                    s.string_lenient(2),
                    if s.top() >= 3 {
                        f64_to_i32(s.number_lenient(3))
                    } else {
                        i32::from(ROOT_OBJECTIVE)
                    },
                );
                let state = match core.tasks().has(&id, true) {
                    None => TaskState::DUMMY,
                    Some(task) => {
                        let t = task.try_borrow().map_err(q)?;
                        if objective < 0 || objective >= i32::from(t.objective_count(false)) {
                            core.log(LogLevel::Error, &format!("wrong objective num {id}"));
                            TaskState::DUMMY
                        } else {
                            t.objective(objective as u16).state
                        }
                    }
                };
                number(s, f64::from(state.0 as i32))
            }),
        )
        // `set_task_state(state, id[, objective])`.
        .function(
            "set_task_state",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let (state, id, objective) = (
                    f64_to_i32(s.number_lenient(2)) as u32,
                    s.string_lenient(3),
                    if s.top() >= 4 {
                        f64_to_i32(s.number_lenient(4)) as u16
                    } else {
                        ROOT_OBJECTIVE
                    },
                );
                core.tasks().set_state_by_id(
                    &mut ScriptHost { core },
                    &id,
                    TaskState(state),
                    objective,
                );
                Ok(0)
            }),
        )
        .function("give_game_news", f!(give_game_news))
        .function(
            "clear_game_news",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                core.news().borrow_mut().clear();
                Ok(0)
            }),
        )
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[info_portions]\nfiles = infos\n";
    const INFOS: &str = "<xml><info_portion id=\"start\"><task>find_thing</task></info_portion><info_portion id=\"thing_done\"/></xml>";
    const TASKS: &str = "<xml><game_task id=\"find_thing\" prio=\"2\"><title>find_title</title>\
        <objective><text>find_text</text><infoportion_complete>thing_done</infoportion_complete><function_call_complete>jobs.reward</function_call_complete></objective>\
        <objective><text>take_it</text><function_complete>jobs.has_it</function_complete></objective>\
        </game_task></xml>";
    const GLOBALS: &str = "callback = { task_state = 7 } function start_game_callback() end";
    const JOBS: &str = "log = {}
        local function note(text) log[#log + 1] = text end
        has = false
        function has_it(id) return has end
        -- (A task's function gives the next task: the manager is asked from inside its own call.)
        function reward(id)
            note('reward ' .. id .. ' ' .. level.object_by_id(0):get_task_state(id))
            local made = CGameTask()
            made:set_id('next')
            made:set_title('next_title')
            made:set_type(task.additional)
            made:add_complete_func('jobs.never')
            level.object_by_id(0):give_task(made, 0, false)
        end
        function never(id) return false end
        function changed(task, objective, state)
            if state == nil then note('task ' .. task:get_id() .. ' ' .. objective) else note('task ' .. task:get_id() .. ' objective ' .. objective:get_idx() .. ' ' .. state) end
        end";

    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            ("configs/gameplay/infos.xml", INFOS),
            ("configs/gameplay/game_tasks.xml", TASKS),
            ("scripts/_g.script", GLOBALS),
            ("scripts/jobs.script", JOBS),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        engine
            .spawn_object(ObjectSpawn {
                id: 0,
                name: "actor".into(),
                section: "actor".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        engine
            .lua()
            .run_str("level.object_by_id(0):set_callback(callback.task_state, jobs.changed)")
            .unwrap();
        (engine, log)
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine
            .lua()
            .run_str(&format!("local actor = level.object_by_id(0) {code}"))
            .unwrap()
    }

    fn took(engine: &mut crate::Engine) -> String {
        match &engine
            .lua()
            .run_str("local text = table.concat(jobs.log, '; ') jobs.log = {} return text")
            .unwrap()[0]
        {
            Value::Str(text) => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn n(value: f64) -> Value {
        Value::Number(value)
    }

    #[test]
    fn a_task_of_the_games_is_given_followed_and_completed() {
        let (mut engine, log) = game();
        // Shadow of Chernobyl's way in: an info portion gives the task.
        let seen = run(
            &mut engine,
            "actor:give_info_portion('start') local t = actor:get_task('find_thing', true) return t:get_id(), t:get_title(), t:get_objectives_cnt(), t:get_objectives_cnt(true), t:get_state(), actor:is_active_task(t), actor:get_task_state('find_thing'), actor:get_task_state('find_thing', 1), actor:get_task_state('find_thing', 5), actor:get_task_state('nope'), actor:get_task('nope', false)",
        );
        assert_eq!(
            seen,
            vec![
                Value::Str("find_thing".into()),
                Value::Str("find_title".into()),
                n(2.0),
                n(1.0),
                n(1.0),
                Value::Bool(true),
                n(1.0),
                n(1.0),
                n(65535.0),
                n(65535.0),
                Value::Nil
            ]
        );
        assert_eq!(took(&mut engine), "task find_thing objective 0 1");
        assert!(
            log.borrow()
                .iter()
                .any(|line| line.contains("wrong objective num find_thing")),
            "{:?}",
            log.borrow()
        );
        // Its objective's function is asked each frame, and then the objective is done.
        engine.core().update_tasks();
        assert_eq!(took(&mut engine), "");
        engine.lua().run_str("jobs.has = true").unwrap();
        engine.core().update_tasks();
        assert_eq!(took(&mut engine), "task find_thing objective 1 2");
        // The task's own info portion completes it, and its function gives the next
        // task from inside the manager's call.
        run(&mut engine, "actor:give_info_portion('thing_done')");
        engine.core().update_tasks();
        assert_eq!(
            took(&mut engine),
            "reward find_thing 65535; task next 1; task find_thing objective 0 2"
        );
        let seen = run(
            &mut engine,
            "local next = actor:get_task('next', true) return actor:get_task('find_thing', true), actor:get_task('find_thing', false):get_state(), next:get_type(), next:get_title(), task.completed, task.additional",
        );
        assert_eq!(
            seen,
            vec![
                Value::Nil,
                n(2.0),
                n(1.0),
                Value::Str("next_title".into()),
                n(2.0),
                n(1.0)
            ]
        );
        // The scripts set a state themselves.
        run(&mut engine, "actor:set_task_state(task.fail, 'next')");
        assert_eq!(took(&mut engine), "task next 0");
        let ids: Vec<String> = engine
            .core()
            .tasks()
            .tasks()
            .iter()
            .map(|task| task.borrow().id.clone())
            .collect();
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn a_task_the_scripts_build_its_objectives_and_its_place_on_the_map() {
        let (mut engine, _) = game();
        let seen = run(
            &mut engine,
            "local made = CGameTask()
             made:set_id('built') made:set_title('built_title') made:set_description('built_text') made:set_priority(7) made:set_icon_name('ui_icon') made:set_type(task.storyline)
             made:set_map_location('blue_location') made:set_map_object_id(0) made:set_map_hint('here')
             local part = SGameTaskObjective(made, 1)
             part:set_description('part_text') part:add_complete_info('thing_done') part:set_map_location('green_location') part:set_object_id(0)
             made:add_objective(part)
             part:set_description('changed after')
             actor:give_task(made, 0, false)
             local got = actor:get_task('built', true)
             local second = got:get_objective(1)
             return got:get_priority(), got:get_description(), got:get_icon_name(), got:get_map_location(), got:get_map_object_id(), got:get_idx(), second:get_idx(), second:get_description(),
                 second:get_state(), second:get_map_location(), level.map_has_object_spot(0, 'blue_location'), level.map_has_object_spot(0, 'green_location'), made.def_ml_enabled",
        );
        assert_eq!(
            seen[..10],
            [
                n(7.0),
                Value::Str("built_text".into()),
                Value::Str("ui_icon".into()),
                Value::Str("blue_location".into()),
                n(0.0),
                n(0.0),
                n(1.0),
                Value::Str("part_text".into()),
                n(1.0),
                Value::Str("green_location".into())
            ]
        );
        assert_eq!(took(&mut engine), "task built objective 0 1");
        // The task's own place is on the map. The scripts move an objective's there and
        // take the task's off.
        let before: Vec<String> = engine
            .core()
            .map_spots()
            .borrow()
            .get(&0)
            .map(|spots| spots.keys().cloned().collect())
            .unwrap_or_default();
        run(
            &mut engine,
            "local got = actor:get_task('built', true) got:get_objective(1):change_map_location('red_location', 0) got:remove_map_locations(false)",
        );
        let after: Vec<String> = engine
            .core()
            .map_spots()
            .borrow()
            .get(&0)
            .map(|spots| spots.keys().cloned().collect())
            .unwrap_or_default();
        assert_eq!(
            (before, after),
            (
                vec!["blue_location".to_string()],
                vec!["red_location".to_string()]
            )
        );
    }

    #[test]
    fn the_news_in_each_games_form() {
        let (mut engine, _) = game();
        let seen = run(
            &mut engine,
            "local first = actor:give_game_news('sent', 'ui\\\\icons', Frect():set(1, 2, 30, 40), 0, 3000)
             return first, select('#', actor:give_game_news('caption', 'text', 'ui\\\\face', 0, 0)), select('#', actor:give_game_news('later', 'in a while', 'ui\\\\face', 500, 0, 1))",
        );
        assert_eq!(seen, vec![Value::Bool(true), n(0.0), n(0.0)]);
        {
            let news = engine.core().news().borrow();
            let all = news.all();
            assert_eq!(all.len(), 2);
            assert!(
                all[0].text == "sent"
                    && all[0].caption.is_empty()
                    && all[0].texture_rect == [1.0, 2.0, 31.0, 42.0]
                    && all[0].show_time == 3000
            );
            assert!(
                all[1].caption == "caption"
                    && all[1].text == "text"
                    && all[1].show_time == noolith_data::game::news::DEFAULT_NEWS_SHOW_TIME
            );
            assert_eq!(news.deferred_count(), 1);
        }
        run(&mut engine, "actor:clear_game_news()");
        assert!(engine.core().news().borrow().all().is_empty());
    }
}
