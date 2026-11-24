//! The dialogues for the scripts, the port of `ScriptDialogs.cpp` (OpenXRay
//! xrGame: PhraseDialog_script.cpp, PhraseScript.cpp's calls into the scripts,
//! `CInventoryOwner`'s info portions and talking, and `CActor::RunTalkDialog`).
//! It has the data crate's dialogs (`game::dialog`) with the games' functions
//! as their conditions, actions and texts, the classes the scripts build
//! dialogs with (`CPhraseDialog`, `CPhrase` and `CPhraseScript`),
//! `game_object`'s talking functions, and what receiving an info portion does.
//!
//! The talk window over a talk comes with the game's UI.
//!
//! A talk asks the scripts (a phrase's precondition, its action), and those ask
//! back: whether someone is talking, an info portion given, the talk stopped.
//! While the talk is at work, the engine answers such questions from what it
//! saw of the talk as its call began, and leaves what is asked of the talk as
//! signals for it (`TalkSignal`), as the data crate's talk expects.

use crate::alife::Arg;
use crate::engine::{Core, LogLevel, SoundPlay};
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_objects::{ObjectHandle, this};
use crate::exports_planner::core;
use crate::ffi::*;
use crate::game_object::ObjectRef;
use crate::math::Frect;
use crate::state::{Lua, Stack, Value};
use crate::ui::CorePtr;
use noolith_data::cpp::f64_to_i32;
use noolith_data::game::dialog::{
    Answer, Article, ArticleLibrary, DialogData, DialogHost, DialogLibrary, InfoPortionLibrary,
    Question, Talk, TalkSignal, TalkSignals,
};
use noolith_data::text::from_game_bytes;
use noolith_data::ui::talk::{TalkRef, TalkSession, TalkWnd, TalkWndExt};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ACTOR: u16 = 0;

/// The dialogs, and the one talk there can be, for an engine.
pub struct Dialogs {
    loaded: Cell<bool>,
    infos: RefCell<InfoPortionLibrary>,
    articles: RefCell<ArticleLibrary>,
    library: RefCell<DialogLibrary>,
    talk: RefCell<Talk>,
    signals: TalkSignals,
    /// The talk as last seen (on, the actor and the partner): what is answered
    /// while it is at work.
    seen: Cell<(bool, u16, u16)>,
    break_disabled: Cell<bool>,
    /// The voice sound of the last spoken phrase (`CUITalkWnd::m_sound`), or 0.
    voice: Cell<u32>,
    random: Cell<u32>,
}

impl Default for Dialogs {
    fn default() -> Dialogs {
        let talk = Talk::new();
        Dialogs {
            loaded: Cell::new(false),
            infos: RefCell::default(),
            articles: RefCell::default(),
            library: RefCell::default(),
            signals: talk.signals(),
            talk: RefCell::new(talk),
            seen: Cell::new((false, 0xFFFF, 0xFFFF)),
            break_disabled: Cell::new(false),
            voice: Cell::new(0),
            random: Cell::new(0x0254_5F49),
        }
    }
}

/// `CPhraseDialog`: a dialog an init function is filling.
pub struct DialogHandle(Rc<RefCell<DialogData>>);

impl ScriptClass for DialogHandle {}

/// `CPhrase`: a phrase of such a dialog.
pub struct PhraseHandle {
    dialog: Rc<RefCell<DialogData>>,
    id: String,
}

impl ScriptClass for PhraseHandle {}

/// `CPhraseScript`: a phrase's conditions and actions.
pub struct PhraseScriptHandle {
    dialog: Rc<RefCell<DialogData>>,
    id: String,
}

impl ScriptClass for PhraseScriptHandle {}

/// The library asks the scripts through this.
struct ScriptHost<'a> {
    core: &'a Core,
}

impl ScriptHost<'_> {
    /// Calls the function "namespace.name" (its script loaded if need be) with the
    /// arguments, and gives `read` the stack with its one result on top. Returns
    /// `None` if there is no such function or it failed, both told to the log.
    fn call<R>(
        &self,
        name: &str,
        what: &str,
        dialog: &str,
        phrase: &str,
        arguments: &[Arg],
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
                    &format!(
                        "Cannot find {what} [{name}] for phrase [{phrase}] of dialog [{dialog}]"
                    ),
                );
                lua_settop(l, top);
                return None;
            }
            for argument in arguments {
                core.push_argument(argument);
            }
            if lua_pcall(l, arguments.len() as i32, 1, top + 1) != 0 {
                let message = Stack { l }.string_lenient(-1);
                lua_settop(l, top);
                core.log(
                    LogLevel::Error,
                    &format!("{name} (dialog [{dialog}], phrase [{phrase}]): {message}"),
                );
                return None;
            }
            let result = read(l);
            lua_settop(l, top);
            Some(result)
        }
    }
}

/// Returns a function's answer as text: a string, or else nothing.
unsafe fn text_on_top(l: *mut lua_State) -> String {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        if lua_type(l, -1) != LUA_TSTRING {
            return String::new();
        }
        let mut length = 0usize;
        let text = lua_tolstring(l, -1, &mut length);
        if text.is_null() {
            String::new()
        } else {
            from_game_bytes(std::slice::from_raw_parts(text.cast::<u8>(), length))
        }
    }
}

impl DialogHost for ScriptHost<'_> {
    fn has_info(&mut self, info: &str) -> bool {
        self.core
            .alife()
            .is_some_and(|alife| alife.has_info(ACTOR, info))
    }

    fn transfer_info(&mut self, info: &str, give: bool) {
        self.core.transfer_info_portion(ACTOR, info, give);
    }

    fn precondition(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        dialog: &str,
        phrase: &str,
        next: &str,
    ) -> bool {
        let (first, second) = (
            self.core.find_object(speaker1),
            self.core.find_object(speaker2),
        );
        let l = self.core.state();
        if !self.core.function_object(function, LUA_TFUNCTION) {
            // As in X-Ray, a condition that can't be found doesn't stand in the way.
            self.core.log(LogLevel::Error, &format!("Cannot find phrase precondition [{function}] for phrase [{phrase}] of dialog [{dialog}]"));
            return true;
        }
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe { lua_pop(l, 1) };
        let arguments = [
            Arg::GameObject(first.as_ref()),
            Arg::GameObject(second.as_ref()),
            Arg::Text(dialog),
            Arg::Text(phrase),
            Arg::Text(next),
        ];
        // Nothing is no, and anything but a boolean is yes.
        self.call(
            function,
            "phrase precondition",
            dialog,
            phrase,
            &arguments,
            // SAFETY: `l` is the engine's state, with the function's result on top.
            |l| unsafe {
                match lua_type(l, -1) {
                    LUA_TNIL => false,
                    LUA_TBOOLEAN => lua_toboolean(l, -1) != 0,
                    _ => true,
                }
            },
        )
        .unwrap_or(false)
    }

    fn action(&mut self, function: &str, speaker1: u16, speaker2: u16, dialog: &str, phrase: &str) {
        let (first, second) = (
            self.core.find_object(speaker1),
            self.core.find_object(speaker2),
        );
        self.call(
            function,
            "action function",
            dialog,
            phrase,
            &[
                Arg::GameObject(first.as_ref()),
                Arg::GameObject(second.as_ref()),
                Arg::Text(dialog),
                Arg::Text(phrase),
            ],
            |_| (),
        );
    }

    fn phrase_text(&mut self, function: &str, speaker: u16, dialog: &str, phrase: &str) -> String {
        let speaker = self.core.find_object(speaker);
        self.call(
            function,
            "phrase text function",
            dialog,
            phrase,
            &[
                Arg::GameObject(speaker.as_ref()),
                Arg::Text(dialog),
                Arg::Text(phrase),
            ],
            // SAFETY: `l` is the engine's state, with the function's result on top.
            |l| unsafe { text_on_top(l) },
        )
        .unwrap_or_default()
    }

    fn script_text(
        &mut self,
        function: &str,
        speaker1: u16,
        speaker2: u16,
        dialog: &str,
        phrase: &str,
    ) -> String {
        let (first, second) = (
            self.core.find_object(speaker1),
            self.core.find_object(speaker2),
        );
        self.call(
            function,
            "phrase script text",
            dialog,
            phrase,
            &[
                Arg::GameObject(first.as_ref()),
                Arg::GameObject(second.as_ref()),
                Arg::Text(dialog),
                Arg::Text(phrase),
            ],
            // SAFETY: `l` is the engine's state, with the function's result on top.
            |l| unsafe { text_on_top(l) },
        )
        .unwrap_or_default()
    }

    fn init_dialog(&mut self, function: &str, dialog: &mut DialogData) {
        // The scripts fill it through an object of their own for the length of the
        // call.
        let id = dialog.id.clone();
        let shared = Rc::new(RefCell::new(std::mem::take(dialog)));
        let core = self.core;
        let push = || {
            let mut stack = Stack { l: core.state() };
            if stack.push_object(DialogHandle(shared.clone())).is_err() {
                // SAFETY: the engine's own Lua state, which lives as long as the engine does.
                unsafe { lua_pushnil(core.state()) };
            }
        };
        self.call(
            function,
            "init function",
            &id,
            "",
            &[Arg::Push(&push)],
            |_| (),
        );
        *dialog = shared.take();
    }

    fn actor_info_dialogs(&mut self) -> Vec<String> {
        let known = self
            .core
            .alife()
            .and_then(|alife| alife.known_infos(ACTOR))
            .unwrap_or_default();
        let infos = self.core.dialogs.infos.borrow();
        known
            .iter()
            .filter_map(|info| infos.find(info))
            .flat_map(|portion| portion.dialogs.iter().cloned())
            .collect()
    }

    fn attitude(&mut self, from: u16, to: u16) -> i32 {
        self.core
            .alife()
            .map_or(0, |alife| alife.general_goodwill(self.core, from, to))
    }

    fn random(&mut self, n: i32) -> i32 {
        // Park-Miller, as the simulator's own, so the talk's choices repeat from one
        // run to the next.
        let random = &self.core.dialogs.random;
        random.set(((u64::from(random.get()) * 48271) % 2_147_483_647) as u32);
        if n > 0 {
            (random.get() % n as u32) as i32
        } else {
            0
        }
    }

    fn error(&mut self, message: &str) {
        self.core.log(LogLevel::Error, message);
    }
}

impl Core {
    /// Reads the info portions and the dialogs of the game's configs, when first
    /// needed.
    fn load_dialogs(&self) {
        let dialogs = &self.dialogs;
        if dialogs.loaded.replace(true) {
            return;
        }
        let system = self.system_ini();
        let read = |file: &str| {
            self.host()
                .read_file(&format!(
                    "{}/{}",
                    self.config_dir(),
                    file.replace('\\', "/")
                ))
                .map(|bytes| from_game_bytes(&bytes))
        };
        dialogs.infos.borrow_mut().load(&system.borrow(), &read);
        dialogs.articles.borrow_mut().load(&system.borrow(), &read);
        dialogs.library.borrow_mut().load(&system.borrow(), &read);
    }

    pub fn find_article(&self, id: &str) -> Option<Article> {
        self.load_dialogs();
        self.dialogs.articles.borrow().find(id).cloned()
    }

    /// Adds an encyclopedia or diary article to the actor's PDA and fires
    /// `callback.article_info` if newly unlocked.
    pub fn unlock_article(&self, id: &str) -> bool {
        if id.is_empty() {
            return false;
        }
        let Some(art) = self.find_article(id) else {
            return false;
        };
        {
            let mut list = self.unlocked_articles.borrow_mut();
            if list.iter().any(|x| x == id) {
                return false;
            }
            list.push(id.to_string());
        }
        if let Some(actor) = self.find_object(ACTOR) {
            let callback = self.script_callback_id("article_info");
            if callback >= 0 {
                self.object_callback(
                    &actor,
                    callback,
                    &[
                        Arg::GameObject(Some(&actor)),
                        Arg::Text(&art.group),
                        Arg::Text(&art.name),
                        Arg::Number(f64::from(art.kind as i32)),
                    ],
                );
            }
        }
        true
    }

    pub fn disable_article(&self, id: &str) {
        self.unlocked_articles.borrow_mut().retain(|x| x != id);
    }

    /// Gives the talk what the scripts asked of it while it was at work and it
    /// hasn't taken yet.
    fn settle_talk(&self, talk: &mut Talk) {
        let signals: Vec<TalkSignal> = self.dialogs.signals.borrow_mut().drain(..).collect();
        for signal in signals {
            match signal {
                TalkSignal::Stop => talk.stop(),
                TalkSignal::NeedUpdateQuestions => talk.need_update_questions(),
                TalkSignal::IconedMessage {
                    caption,
                    text,
                    texture,
                    texture_rect,
                    template_name,
                } => talk.add_iconed_message(
                    &caption,
                    &text,
                    &texture,
                    texture_rect.as_ref(),
                    &template_name,
                ),
            }
        }
        self.dialogs
            .seen
            .set((talk.active(), talk.actor(), talk.partner()));
    }

    /// Runs `f` on the talk at work with the dialogs and the scripts. Returns
    /// `None` if it is at work already (a script asking from inside one of the
    /// talk's own questions).
    fn with_talk<R>(
        &self,
        work: impl FnOnce(&mut Talk, &mut DialogLibrary, &mut dyn DialogHost) -> R,
    ) -> Option<R> {
        self.load_dialogs();
        let (Ok(mut talk), Ok(mut library)) = (
            self.dialogs.talk.try_borrow_mut(),
            self.dialogs.library.try_borrow_mut(),
        ) else {
            return None;
        };
        let mut host = ScriptHost { core: self };
        let result = work(&mut talk, &mut library, &mut host);
        self.settle_talk(&mut talk);
        Some(result)
    }

    /// Asks something of the talk: done at once, or left for it if it is at work.
    fn tell_talk(&self, signal: TalkSignal) {
        match self.dialogs.talk.try_borrow_mut() {
            Ok(mut talk) => {
                self.dialogs.signals.borrow_mut().push(signal);
                self.settle_talk(&mut talk);
            }
            Err(_) => {
                if signal == TalkSignal::Stop {
                    let (_, actor, partner) = self.dialogs.seen.get();
                    self.dialogs.seen.set((false, actor, partner));
                }
                self.dialogs.signals.borrow_mut().push(signal);
            }
        }
    }

    /// Returns the talk: on, its actor and its partner.
    pub(crate) fn talk_state(&self) -> (bool, u16, u16) {
        match self.dialogs.talk.try_borrow() {
            Ok(talk) => (talk.active(), talk.actor(), talk.partner()),
            Err(_) => self.dialogs.seen.get(),
        }
    }

    /// The talk looks at its questions again (`Talk::NeedUpdateQuestions`).
    pub fn talk_need_update_questions(&self) {
        self.tell_talk(TalkSignal::NeedUpdateQuestions);
    }

    pub fn talk_active(&self) -> bool {
        self.talk_state().0
    }

    /// Returns the questions the actor may pick from (`Talk::questions`).
    pub fn talk_questions(&self) -> Vec<Question> {
        self.dialogs
            .talk
            .try_borrow()
            .map(|talk| talk.questions().to_vec())
            .unwrap_or_default()
    }

    /// Returns what was said so far (`Talk::answers`).
    pub fn talk_answers(&self) -> Vec<Answer> {
        self.dialogs
            .talk
            .try_borrow()
            .map(|talk| talk.answers().to_vec())
            .unwrap_or_default()
    }

    /// `Talk::update`: the questions are found again if something changed.
    pub fn talk_update(&self) {
        self.with_talk(|talk, library, host| talk.update(library, host));
    }

    /// `Talk::ask`: the actor picks a question by its id.
    pub fn talk_ask(&self, question: &str) -> bool {
        self.with_talk(|talk, _, host| talk.ask(host, question))
            .unwrap_or(false)
    }

    /// Returns whether the person's scripts don't let the actor walk away from this
    /// talk.
    pub fn talk_break_disabled(&self) -> bool {
        self.dialogs.break_disabled.get()
    }

    /// Gives an info portion to someone or takes it from them
    /// (`CInventoryOwner::OnReceiveInfo` and `OnDisableInfo`). Returns false if
    /// nothing changed.
    pub fn transfer_info_portion(&self, id: u16, info: &str, give: bool) -> bool {
        let Some(alife) = self.alife().filter(|_| !info.is_empty()) else {
            return false;
        };
        self.load_dialogs();
        if !give {
            if !alife.has_info(id, info) {
                return false;
            }
            alife.disable_info(id, info);
            if id == ACTOR {
                self.tell_talk(TalkSignal::NeedUpdateQuestions);
            }
            return true;
        }
        // Known from now on: its actions run, and the portions it makes stale go.
        if alife.has_info(id, info) {
            return false;
        }
        alife.give_info(id, info);
        let object = self.find_object(id);
        let portion = self.dialogs.infos.borrow().find(info).cloned();
        if let Some(portion) = portion {
            for action in portion.actions.iter().filter(|action| !action.is_empty()) {
                self.info_portion_action(action, info, object.as_ref());
            }
            for stale in &portion.disables {
                self.transfer_info_portion(id, stale, false);
            }
            // `CActor::AddGameTask` and `AddEncyclopediaArticle`: Shadow of Chernobyl's
            // info portions give tasks and unlock/disable encyclopedia & diary articles.
            if id == ACTOR {
                for art_id in &portion.articles_disable {
                    self.disable_article(art_id);
                }
                for art_id in &portion.articles {
                    self.unlock_article(art_id);
                }
                for task in &portion.tasks {
                    self.give_task(task, 0);
                }
            }
        }
        if id == ACTOR {
            // `CActor::OnReceiveInfo`: the actor's info callback, and the talk's questions
            // looked at again.
            if let Some(object) = &object {
                let callback = self.script_callback_id("inventory_info");
                if callback >= 0 {
                    self.object_callback(
                        object,
                        callback,
                        &[Arg::GameObject(Some(object)), Arg::Text(info)],
                    );
                }
            }
            self.tell_talk(TalkSignal::NeedUpdateQuestions);
        }
        true
    }

    fn info_portion_action(&self, action: &str, info: &str, object: Option<&ObjectRef>) {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            if !self.function_object(action, LUA_TFUNCTION) {
                self.log(LogLevel::Error, &format!("Cannot find info portion action [{action}] for phrase [{info}] of dialog []"));
                lua_settop(l, top);
                return;
            }
            self.push_argument(&Arg::GameObject(object));
            lua_pushnil(l);
            if lua_pcall(l, 2, 0, top + 1) != 0 {
                let message = Stack { l }.string_lenient(-1);
                self.log(
                    LogLevel::Error,
                    &format!("{action} (info portion {info}): {message}"),
                );
            }
            lua_settop(l, top);
        }
    }

    /// Returns the start dialog of `CAI_PhraseDialogManager`: the one the scripts
    /// set, or else the character's.
    pub fn start_dialog_of(&self, id: u16) -> String {
        if let Some(set) = self
            .find_object(id)
            .map(|object| object.borrow().start_dialog.clone())
            .filter(|set| !set.is_empty())
        {
            return set;
        }
        let Some(alife) = self.alife() else {
            return String::new();
        };
        let character = alife
            .object(id)
            .filter(|object| object.borrow().kind.is_trader())
            .map(|trader| trader.borrow().trader.specific_character.clone())
            .filter(|character| !character.is_empty());
        character
            .and_then(|character| {
                alife
                    .characters(self)
                    .find(&character)
                    .map(|character| character.start_dialog.clone())
            })
            .unwrap_or_default()
    }

    /// `CActor::RunTalkDialog`: the person is asked (`CInventoryOwner::OfferTalk`:
    /// talking allowed, both alive), then the talk starts
    /// (`CUITalkWnd::InitTalkDialog`). Returns false if there is no talk.
    pub fn start_talk(&self, partner_id: u16) -> bool {
        let (Some(actor), Some(partner)) = (self.find_object(ACTOR), self.find_object(partner_id))
        else {
            return false;
        };
        if partner_id == ACTOR {
            return false;
        }
        let (talk_enabled, break_allowed) = {
            let p = partner.borrow();
            (p.talk_enabled, p.break_talk_allowed)
        };
        if !talk_enabled
            || !self.object_alive(&partner.borrow())
            || !self.object_alive(&actor.borrow())
        {
            return false;
        }
        self.load_dialogs();
        if self
            .dialogs
            .library
            .try_borrow()
            .map_or(true, |library| library.count() == 0)
        {
            return false;
        }
        let (actor_dialogs, mechanic_mode) = self
            .alife()
            .and_then(|alife| {
                let character = alife
                    .object(partner_id)
                    .filter(|object| object.borrow().kind.is_trader())
                    .map(|trader| trader.borrow().trader.specific_character.clone())
                    .filter(|character| !character.is_empty())?;
                alife
                    .characters(self)
                    .find(&character)
                    .map(|c| (c.actor_dialogs.clone(), c.mechanic_mode))
            })
            .unwrap_or_default();
        self.dialogs.break_disabled.set(!break_allowed);
        let start_dialog = self.start_dialog_of(partner_id);
        // What the scripts see of the talk while it starts.
        let before = self.dialogs.seen.replace((true, ACTOR, partner_id));
        let started = self.with_talk(|talk, library, host| {
            talk.start(
                library,
                host,
                ACTOR,
                partner_id,
                &start_dialog,
                actor_dialogs,
            );
            talk.active()
        });
        if started.is_none() {
            self.dialogs.seen.set(before);
        }
        if !started.unwrap_or(false) {
            return false;
        }
        if !self.ui_state.talk_menu_shown.replace(true) {
            self.notify_actor_menu_mode(10);
        }
        // `CUIGameSP::StartTalk`: the talk window over the game.
        if self.is_game_ui_active() {
            let game = self.game_ui();
            if let Some(window) = game.get_talk_wnd() {
                let talk_wnd = window.as_any().downcast_ref::<TalkWnd>();
                if let Some(talk_wnd) = talk_wnd {
                    let stop_core = CorePtr::new(self);
                    *talk_wnd.tw().on_stop.borrow_mut() = Some(Rc::new(move || {
                        if let Some(core) = stop_core.upgrade() {
                            core.stop_talk();
                        }
                    }));
                    let trade_core = CorePtr::new(self);
                    *talk_wnd.tw().on_trade.borrow_mut() = Some(Rc::new(move || {
                        if let Some(core) = trade_core.upgrade() {
                            core.start_trade(partner_id);
                        }
                    }));
                    let upgrade_core = CorePtr::new(self);
                    *talk_wnd.tw().on_upgrade.borrow_mut() = Some(Rc::new(move || {
                        if let Some(core) = upgrade_core.upgrade() {
                            core.start_upgrade(partner_id);
                        }
                    }));
                    let phrase_core = CorePtr::new(self);
                    *talk_wnd.tw().on_phrase.borrow_mut() = Some(Rc::new(move |text, actor| {
                        if let Some(core) = phrase_core.upgrade() {
                            core.play_phrase_voice(partner_id, text, actor);
                        }
                    }));
                }
                let trade = partner.borrow().trade_enabled;
                let session: TalkRef = Rc::new(TalkOfCore(CorePtr::new(self)));
                game.show_talk(
                    Some(session),
                    &self.speaker_name(ACTOR),
                    &self.speaker_name(partner_id),
                    self.dialogs.break_disabled.get(),
                    trade,
                );
                if mechanic_mode {
                    window.set_talk_mechanic(true);
                }
            }
        }
        true
    }

    /// Ends the talk, with the trade over it and the talk window.
    pub fn stop_talk(&self) {
        self.stop_phrase_voice();
        self.stop_trade();
        self.stop_upgrade();
        self.tell_talk(TalkSignal::Stop);
        if self.has_game_ui() {
            self.game_ui().hide_talk();
        }
        if self.ui_state.talk_menu_shown.replace(false) {
            self.notify_actor_menu_mode(11);
        }
    }

    /// Stops any phrase voiceover still playing (`CUITalkWnd::m_sound`).
    fn stop_phrase_voice(&self) {
        let old = self.dialogs.voice.replace(0);
        if old != 0 {
            self.host().stop_sound(old, false);
        }
    }

    /// `CUITalkWnd::PlaySnd`: plays `characters_voice\dialogs\<text>` at the
    /// speaker's head when the other person speaks a voiced line.
    fn play_phrase_voice(&self, partner_id: u16, text: &str, actor: bool) {
        if actor || text.is_empty() {
            return;
        }
        let name = format!("characters_voice\\dialogs\\{text}");
        if self.host().sound_length(&name) == 0 {
            return;
        }
        self.stop_phrase_voice();
        let head = self.find_object(partner_id).and_then(|object| {
            let p = object.try_borrow().ok()?.position();
            Some([p.x, p.y + 1.8, p.z])
        });
        let play = match head {
            Some(position) => SoundPlay {
                name,
                positioned: true,
                position,
                ..SoundPlay::default()
            },
            None => SoundPlay {
                name,
                ..SoundPlay::default()
            },
        };
        self.dialogs.voice.set(self.host().start_sound(&play));
    }

    /// Returns a speaker's name as the talk window shows it (`SpeakerName`: the
    /// trader's character name, translated).
    fn speaker_name(&self, id: u16) -> String {
        let name = self
            .alife()
            .and_then(|alife| alife.object(id))
            .filter(|object| object.borrow().kind.is_trader())
            .map(|trader| trader.borrow().trader.character_name.clone())
            .unwrap_or_default();
        if self.ui.borrow().is_some() {
            self.ui_context().borrow().strings.translate(&name)
        } else {
            name
        }
    }
}

/// The talk as the talk window drives it.
struct TalkOfCore(CorePtr);

impl TalkSession for TalkOfCore {
    fn active(&self) -> bool {
        self.0.upgrade().is_some_and(|core| core.talk_active())
    }
    fn update(&self) {
        if let Some(core) = self.0.upgrade() {
            core.talk_update();
        }
    }
    fn ask(&self, question_id: &str) {
        if let Some(core) = self.0.upgrade() {
            core.talk_ask(question_id);
        }
    }
    fn answers(&self) -> Vec<Answer> {
        self.0
            .upgrade()
            .map_or_else(Vec::new, |core| core.talk_answers())
    }
    fn questions(&self) -> Vec<Question> {
        self.0
            .upgrade()
            .map_or_else(Vec::new, |core| core.talk_questions())
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn is_talking(core: &Core, object: &ObjectRef) -> Result<bool, String> {
    let id = object.try_borrow().map_err(q)?.desc.id;
    let (active, actor, partner) = core.talk_state();
    Ok(active && (id == actor || id == partner))
}

/// `give_talk_message`'s forms: (text, texture, rect, template), with the
/// icon's rectangle as x, y, width and height (Shadow of Chernobyl's), or
/// (text, texture, template). `give_talk_message2` has a caption first.
fn talk_message(
    core: &Core,
    caption: &str,
    text: &str,
    texture: &str,
    rect: Option<[f32; 4]>,
    template_name: &str,
) {
    core.tell_talk(TalkSignal::IconedMessage {
        caption: caption.to_string(),
        text: text.to_string(),
        texture: texture.to_string(),
        texture_rect: rect,
        template_name: template_name.to_string(),
    });
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

fn script_of(stack: &Stack) -> Result<(Rc<RefCell<DialogData>>, String), String> {
    stack
        .with(1, |h: &PhraseScriptHandle| (h.dialog.clone(), h.id.clone()))
        .map_err(q)
}

/// One of `CPhraseScript`'s adders: hands the text at 2 to the phrase's script.
fn add_to_script(
    stack: &mut Stack,
    add: fn(&mut noolith_data::game::dialog::DialogScript, &str),
) -> Result<i32, String> {
    let (dialog, id) = script_of(stack)?;
    let text = stack.string_lenient(2);
    if let Some(phrase) = dialog.try_borrow_mut().map_err(q)?.find_mut(&id) {
        add(&mut phrase.script, &text);
    }
    Ok(0)
}

/// Registers `CPhraseScript`, `CPhrase` and `CPhraseDialog` (`ExportDialogs`'s
/// classes).
pub fn register_dialogs(lua: &mut Lua) -> Result<(), String> {
    use noolith_data::game::dialog::DialogScript;
    lua.class::<PhraseScriptHandle>("CPhraseScript")
        .function(
            "AddPrecondition",
            f!(|s| add_to_script(s, DialogScript::add_precondition)),
        )
        .function(
            "AddAction",
            f!(|s| add_to_script(s, DialogScript::add_action)),
        )
        .function(
            "AddHasInfo",
            f!(|s| add_to_script(s, DialogScript::add_has_info)),
        )
        .function(
            "AddDontHasInfo",
            f!(|s| add_to_script(s, DialogScript::add_dont_has_info)),
        )
        .function(
            "AddGiveInfo",
            f!(|s| add_to_script(s, DialogScript::add_give_info)),
        )
        .function(
            "AddDisableInfo",
            f!(|s| add_to_script(s, DialogScript::add_disable_info)),
        )
        .function(
            "SetScriptText",
            f!(|s| add_to_script(s, DialogScript::set_script_text)),
        )
        .register()?;
    lua.class::<PhraseHandle>("CPhrase")
        .function(
            "GetPhraseScript",
            f!(|s| {
                let (dialog, id) = s
                    .with(1, |h: &PhraseHandle| (h.dialog.clone(), h.id.clone()))
                    .map_err(q)?;
                s.push_object(PhraseScriptHandle { dialog, id })?;
                Ok(1)
            }),
        )
        .register()?;
    lua.class::<DialogHandle>("CPhraseDialog")
        // `CPhraseDialog::AddPhrase`: the new phrase, or nil when its id is there
        // already.
        .function(
            "AddPhrase",
            f!(|s| {
                let dialog = s.with(1, |h: &DialogHandle| h.0.clone()).map_err(q)?;
                let (text, id, previous, goodwill) = (
                    s.string_lenient(2),
                    s.string_lenient(3),
                    s.string_lenient(4),
                    f64_to_i32(s.number_lenient(5)),
                );
                let added = dialog
                    .try_borrow_mut()
                    .map_err(q)?
                    .add_phrase(&text, &id, &previous, goodwill)
                    .is_some();
                if added {
                    s.push_object(PhraseHandle { dialog, id })?;
                } else {
                    s.push(&Value::Nil);
                }
                Ok(1)
            }),
        )
        .register()
}

/// Adds the talking functions and the info portions to `game_object`
/// (`ExportDialogs`, and ScriptObjects.cpp's `give_info_portion` and
/// `disable_info_portion`).
pub(crate) fn add_dialogs(class: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    class
        .function(
            "give_info_portion",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let id = this.try_borrow().map_err(q)?.desc.id;
                let changed = core.transfer_info_portion(id, &s.string_lenient(2), true);
                boolean(s, changed)
            }),
        )
        .function(
            "disable_info_portion",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let id = this.try_borrow().map_err(q)?.desc.id;
                let changed = core.transfer_info_portion(id, &s.string_lenient(2), false);
                boolean(s, changed)
            }),
        )
        .function(
            "is_talking",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let talking = is_talking(core, &this)?;
                boolean(s, talking)
            }),
        )
        .function(
            "stop_talk",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                if is_talking(core, &this)? {
                    core.stop_talk();
                }
                Ok(0)
            }),
        )
        // `CScriptGameObject::RunTalkDialog`: the actor starts a talk with someone,
        // whether they offered or not.
        .function(
            "run_talk_dialog",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                if this.try_borrow().map_err(q)?.desc.id != ACTOR {
                    core.log(LogLevel::Error, "run_talk_dialog applicable only for actor");
                    return Ok(0);
                }
                let partner = s.with(2, |h: &ObjectHandle| h.0.clone()).ok();
                let disable_break = s.top() >= 3 && s.boolean(3);
                if let Some(partner) = partner {
                    let id = partner.try_borrow().map_err(q)?.desc.id;
                    if core.start_talk(id) {
                        core.dialogs.break_disabled.set(disable_break);
                    }
                }
                Ok(0)
            }),
        )
        // X-Ray's does nothing either.
        .function(
            "switch_to_talk",
            f!(|s| {
                this(s)?;
                Ok(0)
            }),
        )
        .function(
            "get_start_dialog",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let dialog = core.start_dialog_of(this.try_borrow().map_err(q)?.desc.id);
                s.push(&Value::Str(dialog));
                Ok(1)
            }),
        )
        .function(
            "give_talk_message",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                let (text, texture) = (s.string_lenient(2), s.string_lenient(3));
                match s.get::<Frect>(4) {
                    Ok(rect) => talk_message(
                        core,
                        "",
                        &text,
                        &texture,
                        Some([rect.x1, rect.y1, rect.x1 + rect.x2, rect.y1 + rect.y2]),
                        &s.string_lenient(5),
                    ),
                    Err(_) => talk_message(core, "", &text, &texture, None, &s.string_lenient(4)),
                }
                Ok(0)
            }),
        )
        .function(
            "give_talk_message2",
            f!(|s| {
                let core = core(s)?;
                this(s)?;
                talk_message(
                    core,
                    &s.string_lenient(2),
                    &s.string_lenient(3),
                    &s.string_lenient(4),
                    None,
                    &s.string_lenient(5),
                );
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

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[stalker]\nclass = AI_STL_S\n[dialogs]\nfiles = talks\n[info_portions]\nfiles = infos\n";
    const INFOS: &str = "<xml><info_portion id=\"knows_job\"><dialog>job_dialog</dialog><disable>old_news</disable><action>talk.heard</action><action>talk.nowhere</action></info_portion>\
        <info_portion id=\"old_news\"/><info_portion id=\"plain\"/></xml>";
    const TALKS: &str = "<xml>\
        <dialog id=\"hello_dialog\"><phrase_list><phrase id=\"0\"><text>hello_0</text></phrase></phrase_list></dialog>\
        <dialog id=\"job_dialog\"><has_info>knows_job</has_info><phrase_list>\
        <phrase id=\"0\"><text>job_0</text><next>1</next></phrase>\
        <phrase id=\"1\"><text>job_1</text><action>talk.offered</action><next>2</next><next>3</next></phrase>\
        <phrase id=\"2\"><text>job_2_yes</text><precondition>talk.willing</precondition><give_info>plain</give_info><next>4</next></phrase>\
        <phrase id=\"3\"><text>job_3_no</text><action>talk.walk_away</action></phrase>\
        <phrase id=\"4\"><script_text>talk.thanks</script_text></phrase></phrase_list></dialog>\
        <dialog id=\"built\"><init_func>talk.build</init_func></dialog>\
        </xml>";
    const GLOBALS: &str = "callback = { inventory_info = 4 } function start_game_callback() end
        class 'se_stalker' (cse_alife_human_stalker) function se_stalker:__init(section) super(section) end";
    const TALK: &str = "log = {}
        local function note(text) log[#log + 1] = text end
        local function name(object) return object and object:name() or 'nobody' end
        function heard(object, nothing) note('heard ' .. name(object) .. ' ' .. tostring(nothing)) end
        function offered(first, second, dialog, phrase)
            note('offered ' .. name(first) .. ' ' .. name(second) .. ' ' .. dialog .. ' ' .. phrase .. ' ' .. tostring(first:is_talking()) .. ' ' .. tostring(second:is_talking()))
            second:give_talk_message('st_given', 'ui_icon', 'iconed_answer_item')
        end
        willing_answer = true
        function willing(first, second, dialog, phrase, next) note('willing ' .. phrase .. '>' .. next) return willing_answer end
        function thanks(speaker, dialog, phrase) return 'thanks from ' .. name(speaker) end
        function walk_away(first, second) first:stop_talk() note('left ' .. tostring(first:is_talking())) end
        function build(dialog)
            local phrase = dialog:AddPhrase('built_0', '0', '', -10000)
            phrase:GetPhraseScript():AddDontHasInfo('plain')
            note('built ' .. type(dialog:AddPhrase('again', '0', '', 0)))
            dialog:AddPhrase('built_1', '1', '0', -10000):GetPhraseScript():AddGiveInfo('old_news')
        end";

    /// Makes the actor (0) and a person (1) on the level.
    fn game() -> (crate::Engine, Rc<RefCell<Vec<String>>>) {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/script.ltx",
                "[common]\nclass_registrators = registrator.register\n",
            ),
            ("configs/gameplay/infos.xml", INFOS),
            ("configs/gameplay/talks.xml", TALKS),
            ("scripts/_g.script", GLOBALS),
            ("scripts/talk.script", TALK),
            (
                "scripts/registrator.script",
                "function register(factory) factory:register('vector', '_G.se_stalker', 'AI_STL_S', 'script_stalker') end",
            ),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        assert_eq!(
            engine
                .lua()
                .run_str("return alife():create('stalker', vector():set(3, 0, 4), 0, 0).id")
                .unwrap(),
            vec![Value::Number(1.0)]
        );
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
        (engine, log)
    }

    fn run(engine: &mut crate::Engine, code: &str) -> Vec<Value> {
        engine
            .lua()
            .run_str(&format!(
                "local actor, wolf = level.object_by_id(0), level.object_by_id(1) {code}"
            ))
            .unwrap()
    }

    fn took(engine: &mut crate::Engine) -> String {
        match &engine
            .lua()
            .run_str("local text = table.concat(talk.log, '; ') talk.log = {} return text")
            .unwrap()[0]
        {
            Value::Str(text) => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_info_portion_is_given_once_runs_its_actions_and_takes_the_stale_ones() {
        let (mut engine, log) = game();
        let seen = run(
            &mut engine,
            "told = {} actor:set_callback(callback.inventory_info, function(who, info) told[#told + 1] = who:name() .. ' ' .. info end)
             local had = { actor:give_info_portion('old_news'), wolf:give_info_portion('old_news') }
             local given = { actor:give_info_portion('knows_job'), actor:give_info_portion('knows_job'), actor:give_info_portion(''), actor:give_info_portion(nil) }
             return had[1], had[2], given[1], given[2], given[3], given[4], actor:has_info('knows_job'), actor:has_info('old_news'), wolf:has_info('old_news'), table.concat(told, '; '),
                 actor:disable_info_portion('knows_job'), actor:disable_info_portion('knows_job'), actor:has_info('knows_job'), wolf:give_info_portion('made_up'), wolf:has_info('made_up')",
        );
        let (yes, no) = (Value::Bool(true), Value::Bool(false));
        assert_eq!(
            seen,
            vec![
                yes.clone(),
                yes.clone(),
                yes.clone(),
                no.clone(),
                no.clone(),
                no.clone(),
                yes.clone(),
                no.clone(),
                yes.clone(),
                Value::Str("actor old_news; actor knows_job".into()),
                yes.clone(),
                no.clone(),
                no,
                yes.clone(),
                yes
            ]
        );
        assert_eq!(took(&mut engine), "heard actor nil");
        assert!(
            log.borrow().iter().any(|line| line.contains(
                "Cannot find info portion action [talk.nowhere] for phrase [knows_job] of dialog []"
            )),
            "{:?}",
            log.borrow()
        );
    }

    #[test]
    fn a_talk_asks_the_scripts_and_they_ask_back() {
        let (mut engine, _) = game();
        // Nobody talks to someone who won't. Then the person opens with their start
        // dialog.
        run(&mut engine, "wolf:disable_talk()");
        assert!(
            !engine.core().start_talk(1)
                && !engine.core().start_talk(0)
                && !engine.core().start_talk(9)
        );
        let seen = run(
            &mut engine,
            "wolf:enable_talk() wolf:set_start_dialog('hello_dialog') return wolf:get_start_dialog(), actor:get_start_dialog(), wolf:is_talking()",
        );
        assert_eq!(
            seen,
            vec![
                Value::Str("hello_dialog".into()),
                Value::Str(String::new()),
                Value::Bool(false)
            ]
        );
        assert!(engine.core().start_talk(1) && engine.core().talk_active());
        assert_eq!(
            run(&mut engine, "return wolf:is_talking(), actor:is_talking()"),
            vec![Value::Bool(true), Value::Bool(true)]
        );
        let said: Vec<String> = engine
            .core()
            .talk_answers()
            .iter()
            .map(|answer| answer.text.clone())
            .collect();
        assert_eq!(said, ["hello_0"]);
        assert!(engine.core().talk_questions().is_empty());
        // An info portion the actor gets while talking opens its dialog at the talk's
        // next look.
        run(&mut engine, "actor:give_info_portion('knows_job')");
        engine.core().talk_update();
        let topics: Vec<String> = engine
            .core()
            .talk_questions()
            .iter()
            .map(|question| question.id.clone())
            .collect();
        assert_eq!(topics, ["job_dialog"]);
        took(&mut engine);
        // The person's answer runs its action, which asks who is talking and adds a
        // message.
        assert!(engine.core().talk_ask("job_dialog"));
        engine.core().talk_update();
        assert_eq!(
            took(&mut engine),
            "offered wolf actor job_dialog 1 true true; willing 1>2"
        );
        let said: Vec<String> = engine
            .core()
            .talk_answers()
            .iter()
            .map(|answer| answer.text.clone())
            .collect();
        assert_eq!(said, ["hello_0", "job_0", "job_1", "st_given"]);
        let offers: Vec<String> = engine
            .core()
            .talk_questions()
            .iter()
            .map(|question| question.id.clone())
            .collect();
        assert_eq!(offers, ["2", "3"]);
        // A phrase gives its info portion, and the person's text is a function's.
        assert!(engine.core().talk_ask("2"));
        engine.core().talk_update();
        assert_eq!(
            run(&mut engine, "return actor:has_info('plain')"),
            vec![Value::Bool(true)]
        );
        assert_eq!(
            engine
                .core()
                .talk_answers()
                .last()
                .map(|answer| answer.text.clone()),
            Some("thanks from wolf".to_string())
        );
        // An action may end the talk from inside it.
        took(&mut engine);
        assert!(engine.core().talk_ask("job_dialog"));
        engine.core().talk_update();
        assert!(engine.core().talk_ask("3"));
        assert!(took(&mut engine).ends_with("left false"));
        assert!(!engine.core().talk_active());
        assert_eq!(
            run(&mut engine, "return wolf:is_talking(), actor:is_talking()"),
            vec![Value::Bool(false), Value::Bool(false)]
        );
        // The scripts start one and stop it.
        run(
            &mut engine,
            "wolf:run_talk_dialog(actor) actor:run_talk_dialog(wolf, true)",
        );
        assert!(engine.core().talk_active() && engine.core().talk_break_disabled());
        run(&mut engine, "wolf:stop_talk()");
        assert!(!engine.core().talk_active());
    }

    #[test]
    fn a_dialog_without_phrases_is_built_by_its_function() {
        let (mut engine, _) = game();
        run(
            &mut engine,
            "wolf:enable_talk() wolf:set_start_dialog('built')",
        );
        assert!(engine.core().start_talk(1));
        assert_eq!(took(&mut engine), "built nil");
        let said: Vec<String> = engine
            .core()
            .talk_answers()
            .iter()
            .map(|answer| answer.text.clone())
            .collect();
        assert_eq!(said, ["built_0"]);
        let offers: Vec<String> = engine
            .core()
            .talk_questions()
            .iter()
            .map(|question| question.text.clone())
            .collect();
        assert_eq!(offers, ["built_1"]);
        assert!(engine.core().talk_ask("1"));
        assert_eq!(
            run(&mut engine, "return actor:has_info('old_news')"),
            vec![Value::Bool(true)]
        );
    }
}
