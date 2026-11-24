//! The engine's side of the UI, the port of `ScriptUi.cpp`'s engine glue
//! (`Engine::GameUi`, `Bindings`, `MainMenu`, `UiFrame`, the tutorials and
//! `ExecuteConsole`'s UI commands): the game's UI over the level, the key
//! bindings, the main menu made from the scripts' `MAIN_MNU` class, the
//! sequences of game_tutorials.xml, and the frame that draws them into the UI
//! context's draw list. What the scripts see of the UI is in `exports_ui`.
//!
//! The data crate's UI calls back into whoever runs it (the main menu makes its
//! start dialog, a sequence's items run the scripts), and the scripts call into
//! it again from there. Its parts are behind cells here. The sequencer, used
//! through `&mut`, takes what the scripts ask of it while it is at work (a
//! sequence started or stopped) once its call has returned.

use crate::engine::{Core, LogLevel, SoundPlay};
use crate::ffi::*;
use crate::state::Stack;
use noolith_data::ui::core::{Vec2, with_ui};
use noolith_data::ui::dialog::{ScriptWndData, current_dialog_holder, set_current_dialog_holder};
use noolith_data::ui::game::GameUi;
use noolith_data::ui::input::KeyBindings;
use noolith_data::ui::key_binding::SharedBindings;
use noolith_data::ui::main_menu::MainMenu;
use noolith_data::ui::sequencer::{Sequencer, SequencerHost};
use noolith_data::ui::window::{WindowExt, Wnd, try_data};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::rc::{Rc, Weak};

/// What the scripts asked of a sequence while it was at work.
enum TutorialRequest {
    Start(String),
    Stop,
}

/// The UI's parts, for an engine.
#[derive(Default)]
pub struct UiState {
    game_ui: RefCell<Option<Rc<GameUi>>>,
    game_ui_active: Cell<bool>,
    bindings: RefCell<Option<SharedBindings>>,
    main_menu: RefCell<Option<Rc<MainMenu>>>,
    /// The scripts' object of the main menu's start dialog (luabind's
    /// `startDialogObject`).
    start_dialog: Cell<Option<c_int>>,
    tutorial: RefCell<Option<Sequencer>>,
    /// The sequence as last seen, for a script asking while it is at work.
    tutorial_active: Cell<bool>,
    tutorial_requests: RefCell<Vec<TutorialRequest>>,
    tutorial_sounds: RefCell<BTreeMap<String, u32>>,
    /// Windows a script made and handed to the engine's functions (`AttachChild`,
    /// `AddWindow`, ...): their script objects, held as luabind's `adopt` holds
    /// them while the window has a parent.
    pub(crate) adopted: RefCell<Vec<(Weak<dyn noolith_data::ui::window::Window>, c_int)>>,
    /// The body or box being searched, the trader traded with, or the mechanic upgrading.
    pub(crate) search: RefCell<Option<Rc<crate::inventory::HeldThings>>>,
    pub(crate) trade: RefCell<Option<Rc<crate::inventory::TraderThings>>>,
    pub(crate) upgrade: RefCell<Option<Rc<crate::inventory::MechanicThings>>>,
    pub(crate) actor_menu_mode: Cell<i32>,
    pub(crate) talk_menu_shown: Cell<bool>,
    pub(crate) last_faction_war_ms: Cell<u32>,
}

/// A weak handle to the engine's `Core`, for UI callbacks and windows that may
/// outlive a single call (or even the engine itself) without raw pointers.
#[derive(Clone)]
pub(crate) struct CorePtr(Weak<Core>);

impl CorePtr {
    pub(crate) fn new(core: &Core) -> CorePtr {
        CorePtr(core.weak())
    }

    pub(crate) fn upgrade(&self) -> Option<Rc<Core>> {
        self.0.upgrade()
    }
}

/// Returns a sequence's page of the PDA by its `pda_section`.
fn pda_tab(section: &str) -> &'static str {
    match section {
        "pda_map" => "eptMap",
        "pda_tasks" => "eptTasks",
        "pda_fraction_war" => "eptFractionWar",
        "pda_statistics" => "eptStatistics",
        "pda_ranking" => "eptRanking",
        "pda_logs" => "eptLogs",
        _ => "",
    }
}

impl Core {
    /// Returns the game's UI (`CUIGameCustom`), made when first asked for.
    pub fn game_ui(&self) -> Rc<GameUi> {
        if let Some(game) = self.ui_state.game_ui.borrow().clone() {
            game.set_time_global(self.host().time_global());
            return game;
        }
        self.ui_context();
        // The main menu's holder stays the current one while it's up, and the game's is
        // made aside.
        let current = current_dialog_holder();
        let game = GameUi::new();
        set_current_dialog_holder(current.as_ref());
        game.set_bindings(Some(self.bindings()));
        game.init();
        game.set_actor(self.game_actor());
        game.hud_visible.set(self.hud_visible());
        let core_nv = CorePtr::new(self);
        *game.on_night_vision.borrow_mut() = Some(Rc::new(move || {
            if let Some(core) = core_nv.upgrade() {
                core.switch_night_vision();
            }
        }));
        let core_eat = CorePtr::new(self);
        *game.on_use_item.borrow_mut() =
            Some(Rc::new(move |item: &noolith_data::game::actor::Item| {
                if let Some(core) = core_eat.upgrade() {
                    core.notify_actor_used_player_item(item.id);
                }
            }));
        if let Some(warnings) = with_ui(|ui| ui.warnings().to_vec()) {
            for warning in warnings {
                self.log(LogLevel::Detail, &format!("UI: {warning}"));
            }
        }
        *self.ui_state.game_ui.borrow_mut() = Some(game.clone());
        // The custom statics' end times are in the scripts' clock.
        game.set_time_global(self.host().time_global());
        game
    }

    pub fn has_game_ui(&self) -> bool {
        self.ui_state.game_ui.borrow().is_some()
    }

    /// Makes the game's UI the one over the screen (the level runs, no main menu):
    /// the dialogs go to it and its windows open.
    pub fn set_game_ui_active(&self, active: bool) {
        self.ui_state.game_ui_active.set(active);
    }

    pub fn is_game_ui_active(&self) -> bool {
        self.ui_state.game_ui_active.get()
    }

    /// Returns the game's UI if it is the one over the screen.
    pub(crate) fn active_game_ui(&self) -> Option<Rc<GameUi>> {
        if self.is_game_ui_active() {
            Some(self.game_ui())
        } else {
            None
        }
    }

    /// Returns the key bindings: the game's defaults, with the player's own
    /// (user.ltx's bind lines) over them.
    pub fn bindings(&self) -> SharedBindings {
        if let Some(bindings) = self.ui_state.bindings.borrow().clone() {
            return bindings;
        }
        let context = self.ui_context();
        let mut keys = KeyBindings::default();
        keys.load(&context.borrow().fs);
        if let Some(user) = self.host().read_user_config() {
            for line in user.lines() {
                keys.execute(line.trim_end_matches('\r'));
            }
        }
        let bindings: SharedBindings = Rc::new(RefCell::new(keys));
        let weak = Rc::downgrade(&bindings);
        context.borrow_mut().strings.action_key = Some(Box::new(move |action: &str| {
            let dik = weak.upgrade().map_or(0, |keys| {
                keys.try_borrow().map_or(0, |keys| keys.key(action, 0))
            });
            if dik != 0 {
                noolith_data::ui::input::key_display_name(dik)
            } else {
                String::new()
            }
        }));
        *self.ui_state.bindings.borrow_mut() = Some(bindings.clone());
        bindings
    }

    /// Returns the main menu (`CMainMenu`), whose start dialog is the scripts'
    /// `MAIN_MNU` class.
    pub fn main_menu(&self) -> Rc<MainMenu> {
        if let Some(menu) = self.ui_state.main_menu.borrow().clone() {
            return menu;
        }
        self.ui_context();
        let menu = Rc::new(MainMenu::new());
        let create_core = CorePtr::new(self);
        *menu.create_start_dialog.borrow_mut() =
            Some(Rc::new(move || create_core.upgrade()?.make_start_dialog()));
        let destroy_core = CorePtr::new(self);
        *menu.destroy_start_dialog.borrow_mut() = Some(Rc::new(move |_: &Wnd| {
            let Some(core) = destroy_core.upgrade() else {
                return;
            };
            if let Some(kept) = core.ui_state.start_dialog.take() {
                // SAFETY: the engine's own state, and a reference it took in that state's
                // registry.
                unsafe {
                    luaL_unref(core.state(), LUA_REGISTRYINDEX, kept);
                    lua_gc(core.state(), LUA_GCCOLLECT, 0);
                }
            }
        }));
        *self.ui_state.main_menu.borrow_mut() = Some(menu.clone());
        menu
    }

    /// `CMainMenu::ReloadUI`: `NEW_INSTANCE(MAIN_MNU)`, the scripts' `main_menu`
    /// class.
    fn make_start_dialog(&self) -> Option<Wnd> {
        let item = self
            .factory()
            .find(crate::factory::make_clsid("MAIN_MNU"))
            .filter(|item| item.script && item.client.is_some());
        let Some(item) = item else {
            self.log(
                LogLevel::Error,
                "Main menu: no MAIN_MNU class registered (class_registrator)",
            );
            return None;
        };
        let class = item
            .client
            .as_ref()
            .map(|client| client.0)
            .unwrap_or(LUA_NOREF);
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            lua_rawgeti(l, LUA_REGISTRYINDEX, class);
            if lua_pcall(l, 0, 1, top + 1) != 0 {
                let message = Stack { l }.string_lenient(-1);
                lua_settop(l, top);
                self.log(
                    LogLevel::Error,
                    &format!("Main menu: {}: {message}", item.client_class),
                );
                return None;
            }
            let window = Stack { l }
                .with(-1, |h: &crate::exports_ui::WndHandle| h.0.clone())
                .ok()
                .filter(|w| try_data::<ScriptWndData>(&**w).is_some());
            let Some(window) = window else {
                lua_settop(l, top);
                self.log(
                    LogLevel::Error,
                    &format!("Main menu: {} isn't a CUIScriptWnd", item.client_class),
                );
                return None;
            };
            let kept = luaL_ref(l, LUA_REGISTRYINDEX);
            lua_settop(l, top);
            if let Some(old) = self.ui_state.start_dialog.replace(Some(kept)) {
                luaL_unref(l, LUA_REGISTRYINDEX, old);
            }
            Some(window)
        }
    }

    /// Brings the main menu up or down ("main_menu on"). Returns false if it didn't
    /// come up.
    pub fn activate_main_menu(&self, activate: bool) -> bool {
        let menu = self.main_menu();
        menu.activate(activate);
        menu.is_active() == activate
    }

    /// The main menu goes with its start dialog, while the state is there
    /// (`~Engine`).
    pub(crate) fn release_main_menu(&self) {
        let menu = self.ui_state.main_menu.borrow().clone();
        if menu.is_some() {
            self.activate_main_menu(false);
        }
        if let Some(kept) = self.ui_state.start_dialog.take() {
            // SAFETY: the engine's own state, and a reference it took in that state's
            // registry.
            unsafe { luaL_unref(self.state(), LUA_REGISTRYINDEX, kept) };
        }
        drop(menu);
        let menu = self.ui_state.main_menu.borrow_mut().take();
        drop(menu);
    }

    pub fn is_main_menu_active(&self) -> bool {
        self.ui_state
            .main_menu
            .borrow()
            .as_ref()
            .is_some_and(|menu| menu.is_active())
    }

    /// Runs the UI's frame: the main menu or the game's UI over the level, then the
    /// sequence playing, all drawn into the UI context's draw list.
    pub fn ui_frame(&self, time_ms: u32) {
        let Some(context) = self.ui.borrow().clone() else {
            return;
        };
        {
            let mut c = context.borrow_mut();
            c.time_ms = time_ms;
            c.draw.clear();
        }
        let menu = self
            .ui_state
            .main_menu
            .borrow()
            .clone()
            .filter(|menu| menu.is_active());
        if let Some(menu) = &menu {
            menu.on_frame();
            menu.on_render();
        } else if self.is_game_ui_active() && self.game_actor().is_some() {
            let game = self.game_ui();
            let current = current_dialog_holder();
            set_current_dialog_holder(Some(&game.holder));
            game.set_game_time(self.host().game_time());
            game.on_frame();
            let cur_mode = if !game.is_inventory_shown() {
                0
            } else if game.is_trade_shown() {
                2
            } else if game.is_upgrade_shown() {
                3
            } else if game.is_search_shown() {
                4
            } else {
                1
            };
            self.set_actor_menu_mode(cur_mode);
            game.render();
            set_current_dialog_holder(current.as_ref());
        }
        // The sequence playing (a film, slides, tips) goes over them, under the main
        // menu unless it says otherwise.
        let now = time_ms as f32 / 1000.0;
        self.with_tutorial(|tutorial| {
            tutorial.on_frame(now);
            if tutorial.is_active() && (menu.is_none() || tutorial.over_main_menu()) {
                tutorial.draw();
            }
        });
        self.release_orphans();
    }

    /// Lets go of the script objects of adopted windows that have no parent any
    /// more.
    pub(crate) fn release_orphans(&self) {
        let l = self.state();
        self.ui_state.adopted.borrow_mut().retain(|(window, kept)| {
            let held = window.upgrade().is_some_and(|w| w.get_parent().is_some());
            if !held {
                // SAFETY: the engine's own state, and a reference it took in that state's
                // registry.
                unsafe { luaL_unref(l, LUA_REGISTRYINDEX, *kept) };
            }
            held
        });
    }

    /// Runs the sequencer at work, then what the scripts asked of it meanwhile.
    fn with_tutorial(&self, work: impl FnOnce(&mut Sequencer)) {
        {
            let Ok(mut slot) = self.ui_state.tutorial.try_borrow_mut() else {
                return;
            };
            let Some(tutorial) = slot.as_mut() else {
                return;
            };
            work(tutorial);
            self.ui_state.tutorial_active.set(tutorial.is_active());
        }
        let requests: Vec<TutorialRequest> = self
            .ui_state
            .tutorial_requests
            .borrow_mut()
            .drain(..)
            .collect();
        for request in requests {
            match request {
                TutorialRequest::Start(name) => {
                    self.start_tutorial(&name);
                }
                TutorialRequest::Stop => self.stop_tutorial(),
            }
        }
    }

    fn make_sequencer(&self) -> Sequencer {
        let core = CorePtr::new(self);
        let mut tutorial = Sequencer::new();
        let c_call = core.clone();
        let c_check = core.clone();
        let c_frame = core.clone();
        let c_play = core.clone();
        let c_stop = core.clone();
        let c_video = core.clone();
        let c_pause = core.clone();
        let c_paused = core.clone();
        let c_shown = core.clone();
        let c_pda = core;
        tutorial.host = SequencerHost {
            call: Some(Rc::new(move |function: &str| {
                let Some(core) = c_call.upgrade() else { return };
                if let Err(error) = core.call_function(function) {
                    core.log(LogLevel::Error, &format!("sequence: {error}"));
                }
            })),
            check: Some(Rc::new(move |function: &str| {
                c_check
                    .upgrade()
                    .is_none_or(|core| core.check_function(function))
            })),
            frame: Some(Rc::new(move |function: &str, factor: f32| {
                let Some(core) = c_frame.upgrade() else {
                    return;
                };
                let l = core.state();
                // SAFETY: the engine's own Lua state, which lives as long as the engine does.
                unsafe {
                    let top = lua_gettop(l);
                    lua_pushcclosure(l, crate::engine::traceback, 0);
                    if core.function_object(function, LUA_TFUNCTION) {
                        lua_pushnumber(l, f64::from(factor));
                        lua_pcall(l, 1, 0, top + 1);
                    }
                    lua_settop(l, top);
                }
            })),
            play_sound: Some(Rc::new(move |sound: &str| {
                let Some(core) = c_play.upgrade() else {
                    return 0.0;
                };
                let length = core.host().sound_length(sound);
                let handle = core.host().start_sound(&SoundPlay {
                    name: sound.to_string(),
                    ..SoundPlay::default()
                });
                if handle != 0 {
                    core.ui_state
                        .tutorial_sounds
                        .borrow_mut()
                        .insert(sound.to_string(), handle);
                }
                length as f32 / 1000.0
            })),
            stop_sound: Some(Rc::new(move |sound: &str| {
                let Some(core) = c_stop.upgrade() else { return };
                let handle = core.ui_state.tutorial_sounds.borrow_mut().remove(sound);
                if let Some(handle) = handle {
                    core.host().stop_sound(handle, false);
                }
            })),
            video_length: Some(Rc::new(move |texture: &str| {
                c_video
                    .upgrade()
                    .map_or(0.0, |core| core.host().video_length(texture))
            })),
            pause: Some(Rc::new(move |paused: bool| {
                if let Some(core) = c_pause.upgrade() {
                    core.host().set_paused(paused);
                }
            })),
            paused: Some(Rc::new(move || {
                c_paused
                    .upgrade()
                    .is_some_and(|core| core.host().is_paused())
            })),
            game_window_shown: Some(Rc::new(move || {
                let Some(core) = c_shown.upgrade() else {
                    return false;
                };
                core.is_game_ui_active()
                    && core
                        .ui_state
                        .game_ui
                        .borrow()
                        .as_ref()
                        .is_some_and(|game| game.any_dialog())
            })),
            show_pda: Some(Rc::new(move |section: &str| {
                let Some(core) = c_pda.upgrade() else { return };
                let Some(game) = core
                    .ui_state
                    .game_ui
                    .borrow()
                    .clone()
                    .filter(|_| core.is_game_ui_active())
                else {
                    return;
                };
                // `pda_map`, `pda_tasks`, ...: the PDA opens on that page, and no section
                // closes it.
                if section.is_empty() {
                    if game.is_pda_shown() {
                        game.show_pda(false, "");
                    }
                } else {
                    game.show_pda(true, pda_tab(section));
                }
            })),
        };
        tutorial
    }

    /// Calls a function the scripts name for a yes or no. Returns true unless it
    /// answers false (or nothing), or can't be called.
    fn check_function(&self, function: &str) -> bool {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            let mut result = true;
            if self.function_object(function, LUA_TFUNCTION) && lua_pcall(l, 0, 1, top + 1) == 0 {
                result = lua_toboolean(l, -1) != 0;
            }
            lua_settop(l, top);
            result
        }
    }

    /// Starts a sequence of game_tutorials.xml (`CUISequencer::Start`). Returns
    /// false if there is none of that name.
    pub fn start_tutorial(&self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        if self.ui_state.tutorial.try_borrow_mut().is_err() {
            self.ui_state
                .tutorial_requests
                .borrow_mut()
                .push(TutorialRequest::Start(name.to_string()));
            return true;
        }
        let bindings = self.bindings();
        let now = self.ui_context().borrow().time_ms as f32 / 1000.0;
        if self.ui_state.tutorial.borrow().is_none() {
            let made = self.make_sequencer();
            *self.ui_state.tutorial.borrow_mut() = Some(made);
        }
        let mut started = false;
        self.with_tutorial(|tutorial| {
            // X-Ray's `start_tutorial` stops the one playing first.
            if tutorial.is_active() {
                tutorial.stop();
            }
            tutorial.bindings = Some(bindings);
            started = tutorial.start(name, now);
        });
        if !started {
            self.log(
                LogLevel::Warning,
                &format!("sequence: game_tutorials.xml has no \"{name}\""),
            );
        }
        started
    }

    pub fn stop_tutorial(&self) {
        if self.ui_state.tutorial.try_borrow_mut().is_err() {
            self.ui_state.tutorial_active.set(false);
            self.ui_state
                .tutorial_requests
                .borrow_mut()
                .push(TutorialRequest::Stop);
            return;
        }
        self.with_tutorial(|tutorial| {
            if tutorial.is_active() {
                tutorial.stop();
            }
        });
    }

    pub fn has_active_tutorial(&self) -> bool {
        match self.ui_state.tutorial.try_borrow() {
            Ok(tutorial) => tutorial.as_ref().is_some_and(Sequencer::is_active),
            Err(_) => self.ui_state.tutorial_active.get(),
        }
    }

    /// Gives a key to the sequence playing. Returns true if it took it.
    pub fn tutorial_key(&self, dik: i32) -> bool {
        let mut taken = false;
        self.with_tutorial(|tutorial| taken = tutorial.is_active() && tutorial.on_key_press(dik));
        taken
    }

    /// Returns the sequence playing: how many items are left, and the film it
    /// shows.
    pub fn tutorial_progress(&self) -> Option<(usize, String)> {
        let tutorial = self.ui_state.tutorial.try_borrow().ok()?;
        tutorial
            .as_ref()
            .filter(|t| t.is_active())
            .map(|t| (t.items_left(), t.playing_video()))
    }

    /// Runs the console commands that are the UI's (the key bindings, the main
    /// menu). Returns true if it was one.
    pub(crate) fn set_actor_menu_mode(&self, mode: i32) {
        let prev = self.ui_state.actor_menu_mode.replace(mode);
        if prev == mode {
            return;
        }
        if prev != 0 && mode != 0 {
            self.notify_actor_menu_mode(0);
        }
        self.notify_actor_menu_mode(mode);
    }

    /// Invokes `pda.actor_menu_mode(mode)` (Clear Sky) and
    /// `actor_menu.actor_menu_mode(mode)` (Call of Pripyat) when defined.
    pub(crate) fn notify_actor_menu_mode(&self, mode: i32) {
        let l = self.state();
        for func in ["pda.actor_menu_mode", "actor_menu.actor_menu_mode"] {
            // SAFETY: `l` is the engine's own Lua state.
            unsafe {
                let top = lua_gettop(l);
                lua_pushcclosure(l, crate::engine::traceback, 0);
                if self.function_object(func, LUA_TFUNCTION) {
                    lua_pushnumber(l, f64::from(mode));
                    if lua_pcall(l, 1, 0, top + 1) != 0 {
                        let message = Stack { l }.string_lenient(-1);
                        self.log(LogLevel::Error, &format!("{func}: {message}"));
                    }
                }
                lua_settop(l, top);
            }
        }
    }

    pub(crate) fn ui_console(&self, text: &str) -> bool {
        if text.starts_with("bind ")
            || text.starts_with("bind_sec ")
            || text.starts_with("unbind ")
            || text == "unbindall"
        {
            self.bindings().borrow_mut().execute(text);
            return true;
        }
        if text == "default_controls" {
            let bindings = self.bindings();
            let context = self.ui_context();
            let mut keys = bindings.borrow_mut();
            keys.unbind_all();
            keys.load(&context.borrow().fs);
            return true;
        }
        if text == "main_menu" || text.starts_with("main_menu ") {
            let argument = text.get(10..).unwrap_or("");
            let on = if argument.is_empty() {
                !self.is_main_menu_active()
            } else {
                argument == "on" || argument == "1"
            };
            self.activate_main_menu(on);
            return true;
        }
        false
    }

    /// Returns the bindings as saved ("cfg_save"), if they were ever read.
    pub(crate) fn bindings_save_text(&self) -> String {
        self.ui_state
            .bindings
            .borrow()
            .as_ref()
            .map(|keys| keys.borrow().save_text())
            .unwrap_or_default()
    }

    /// Returns the game's UI's cursor, which a dialog over the game wants.
    pub fn ui_cursor(&self) -> Vec2 {
        with_ui(|ui| ui.cursor).unwrap_or_default()
    }
}
