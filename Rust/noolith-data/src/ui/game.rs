//! The in-game UI. The port of `Converter/NoolithData/src/Ui/UiGame.cpp`
//! (OpenXRay xrGame/UIGameCustom and UIGameSP).
//!
//! It has the HUD over the level, and the dialogs the game's keys open (the
//! inventory, the PDA), over one dialog holder. Keys go through the player's
//! bindings (inventory, active_jobs, quick_use_1..4, wpn_1..6, wpn_reload). The
//! host draws its draw list, and feeds it input.
//!
//! The C++ class is a dialog holder, and here it has one (`holder`), as the
//! main menu does. Its callbacks are called with nothing of it or of the actor
//! borrowed.

use crate::game::actor::{ActorRef, Item};
use crate::game::news::GameNews;
use crate::text::strtol;
use crate::ui::actor_menu::{ActorMenu, ActorMenuExt, SearchPartner, TradePartner, UpgradePartner};
use crate::ui::core::{Rect, has_ui, with_ui};
use crate::ui::dialog::DialogHolder;
use crate::ui::hud::{Hud, HudExt};
use crate::ui::key_binding::SharedBindings;
use crate::ui::messages::{MessagesWnd, MessagesWndExt};
use crate::ui::pda::{PdaWnd, PdaWndExt};
use crate::ui::talk::{TalkRef, TalkWnd, TalkWndExt};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A message on the HUD (`SDrawStaticStruct`): a static from
/// ui_custom_msgs.xml, shown until `end_time` (seconds of the scripts'
/// `time_global`, or below 0 for good). The scripts reach it as `m_endTime` and
/// `wnd()`.
pub struct CustomStatic {
    pub id: String,
    pub wnd: Wnd,
    pub end_time: Cell<f32>,
}

impl CustomStatic {
    pub fn is_actual(&self, now: f32) -> bool {
        self.end_time.get() < 0.0 || now < self.end_time.get()
    }
}

type Callback = RefCell<Option<Rc<dyn Fn()>>>;

fn call(callback: &Callback) {
    let f = callback.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

fn translate(id: &str) -> String {
    with_ui(|ui| ui.strings.translate(id)).unwrap_or_else(|| id.to_string())
}

/// `CUIGameSP`.
pub struct GameUi {
    /// `CDialogHolder`, which the C++ class is.
    pub holder: Rc<DialogHolder>,
    /// False with the HUD off (the hide_hud console command, cinematics).
    pub hud_visible: Cell<bool>,
    /// An item thrown out of the inventory, for the world (its section).
    pub on_drop_item: RefCell<Option<crate::ui::actor_menu::DropFn>>,
    /// An item about to be consumed (`CActor::UseInventoryItem`).
    pub on_use_item: RefCell<Option<crate::ui::actor_menu::DropFn>>,
    /// kUSE (the use key): pick up what the player looks at, open a box, or talk
    /// (the host decides).
    pub on_use: Callback,
    /// kNIGHT_VISION: the night vision key (the host switches it if what's worn has
    /// one).
    pub on_night_vision: Callback,
    /// Called once when the search window has closed, however it did.
    pub on_search_closed: Callback,
    /// Called once when the trade window has closed.
    pub on_trade_closed: Callback,
    /// Called once when the technician upgrade window has closed.
    pub on_upgrade_closed: Callback,
    this: Weak<GameUi>,
    custom_statics: RefCell<Vec<Rc<CustomStatic>>>,
    /// ui_custom_msgs.xml, read on first use.
    messages_xml: RefCell<Option<XmlReader>>,
    messages_xml_tried: Cell<bool>,
    time_global: Cell<u32>,
    // The scope (`CWeapon::m_UIScope`): the window of scopes.xml named by the
    // texture, or, where the game has no scopes.xml (Shadow of Chernobyl), the
    // texture over the whole screen.
    scope_wnd: RefCell<Option<Wnd>>,
    scope_texture: RefCell<String>,
    scopes_xml: RefCell<Option<XmlReader>>,
    scopes_xml_tried: Cell<bool>,
    scope_shown: Cell<bool>,
    zoomed_since: Cell<f32>,
    task_title: RefCell<[String; 2]>,
    task_description: RefCell<[String; 2]>,
    task_shown: Cell<bool>,
    hud: RefCell<Option<Wnd>>,
    actor_menu: RefCell<Option<Wnd>>,
    pda: RefCell<Option<Wnd>>,
    talk_wnd: RefCell<Option<Wnd>>,
    messages: RefCell<Option<Wnd>>,
    actor: RefCell<Option<ActorRef>>,
    bindings: RefCell<Option<SharedBindings>>,
}

impl GameUi {
    pub fn new() -> Rc<GameUi> {
        Rc::new_cyclic(|this| GameUi {
            holder: Rc::new(DialogHolder::default()),
            hud_visible: Cell::new(true),
            on_drop_item: RefCell::new(None),
            on_use_item: RefCell::new(None),
            on_use: RefCell::new(None),
            on_night_vision: RefCell::new(None),
            on_search_closed: RefCell::new(None),
            on_trade_closed: RefCell::new(None),
            on_upgrade_closed: RefCell::new(None),
            this: this.clone(),
            custom_statics: RefCell::new(Vec::new()),
            messages_xml: RefCell::new(None),
            messages_xml_tried: Cell::new(false),
            time_global: Cell::new(0),
            scope_wnd: RefCell::new(None),
            scope_texture: RefCell::new(String::new()),
            scopes_xml: RefCell::new(None),
            scopes_xml_tried: Cell::new(false),
            scope_shown: Cell::new(false),
            zoomed_since: Cell::new(-1.0),
            task_title: RefCell::new(Default::default()),
            task_description: RefCell::new(Default::default()),
            task_shown: Cell::new(false),
            hud: RefCell::new(None),
            actor_menu: RefCell::new(None),
            pda: RefCell::new(None),
            talk_wnd: RefCell::new(None),
            messages: RefCell::new(None),
            actor: RefCell::new(None),
            bindings: RefCell::new(None),
        })
    }

    /// Builds the HUD and the dialogs (from the current UI context).
    pub fn init(&self) -> bool {
        // What was built before goes, as the C++ pointers' old windows do.
        let replace = |slot: &RefCell<Option<Wnd>>, new: Option<Wnd>| {
            let old = slot.replace(new);
            if let Some(old) = old {
                window_destroy(&*old);
            }
        };
        let hud: Wnd = Hud::new();
        replace(&self.hud, Some(hud.clone()));
        let hud_ok = hud.init_hud();
        let actor_menu: Wnd = ActorMenu::new();
        replace(&self.actor_menu, Some(actor_menu.clone()));
        if !actor_menu.init_actor_menu() {
            replace(&self.actor_menu, None);
        } else {
            let this_drop = self.this.clone();
            *actor_menu.am().on_drop.borrow_mut() = Some(Rc::new(move |item: &Item| {
                let Some(this) = this_drop.upgrade() else {
                    return;
                };
                let on_drop_item = this.on_drop_item.borrow().clone();
                if let Some(on_drop_item) = on_drop_item {
                    on_drop_item(item);
                }
            }));
            let this_use = self.this.clone();
            *actor_menu.am().on_use_item.borrow_mut() = Some(Rc::new(move |item: &Item| {
                let Some(this) = this_use.upgrade() else {
                    return;
                };
                let on_use_item = this.on_use_item.borrow().clone();
                if let Some(on_use_item) = on_use_item {
                    on_use_item(item);
                }
            }));
        }
        let pda: Wnd = PdaWnd::new();
        replace(&self.pda, Some(pda.clone()));
        if !pda.init_pda() {
            replace(&self.pda, None);
        }
        let talk_wnd: Wnd = TalkWnd::new();
        replace(&self.talk_wnd, Some(talk_wnd.clone()));
        if !talk_wnd.init_talk() {
            replace(&self.talk_wnd, None);
        }
        let messages: Wnd = MessagesWnd::new();
        replace(&self.messages, Some(messages.clone()));
        if !messages.init_messages() {
            replace(&self.messages, None);
        }
        let actor = self.actor.borrow().clone();
        if actor.is_some() {
            self.set_actor(actor);
        }
        hud_ok
    }

    pub fn set_actor(&self, actor: Option<ActorRef>) {
        *self.actor.borrow_mut() = actor.clone();
        if let Some(hud) = self.get_hud() {
            hud.set_hud_actor(actor.clone());
        }
        if let Some(actor_menu) = self.get_actor_menu() {
            actor_menu.set_menu_actor(actor.clone());
        }
        if let Some(pda) = self.get_pda() {
            pda.set_pda_actor(actor);
        }
    }

    pub fn set_bindings(&self, keys: Option<SharedBindings>) {
        *self.bindings.borrow_mut() = keys;
    }

    pub fn get_actor(&self) -> Option<ActorRef> {
        self.actor.borrow().clone()
    }

    pub fn get_hud(&self) -> Option<Wnd> {
        self.hud.borrow().clone()
    }

    pub fn get_actor_menu(&self) -> Option<Wnd> {
        self.actor_menu.borrow().clone()
    }

    pub fn get_pda(&self) -> Option<Wnd> {
        self.pda.borrow().clone()
    }

    pub fn get_talk_wnd(&self) -> Option<Wnd> {
        self.talk_wnd.borrow().clone()
    }

    pub fn get_messages(&self) -> Option<Wnd> {
        self.messages.borrow().clone()
    }

    /// Sets the game's clock (X-Ray's game time) for the PDA.
    pub fn set_game_time(&self, time: u64) {
        if let Some(pda) = self.get_pda() {
            pda.pda().game_time.set(time);
        }
    }

    /// Returns whether any dialog is open (the game's input stops, and the cursor
    /// shows).
    pub fn any_dialog(&self) -> bool {
        self.holder.open_count() > 0
    }

    fn is_open(&self, dialog: &RefCell<Option<Wnd>>) -> bool {
        dialog
            .borrow()
            .as_ref()
            .is_some_and(|d| self.holder.is_dialog_open(&**d))
    }

    pub fn is_inventory_shown(&self) -> bool {
        self.is_open(&self.actor_menu)
    }

    pub fn is_pda_shown(&self) -> bool {
        self.is_open(&self.pda)
    }

    pub fn is_talk_shown(&self) -> bool {
        self.is_open(&self.talk_wnd)
    }

    fn stop(&self, dialog: &RefCell<Option<Wnd>>) {
        let dialog = dialog.borrow().clone();
        if let Some(dialog) = dialog {
            self.holder.stop_dialog(&*dialog);
        }
    }

    /// Shows the talk window over a talk the game runs (`CUIGameSP::StartTalk`):
    /// the other dialogs close, and the weapon lets go. Returns false if the game
    /// has no talk window. `hide_talk` closes it.
    pub fn show_talk(
        &self,
        talk: Option<TalkRef>,
        our_name: &str,
        others_name: &str,
        break_disabled: bool,
        trade: bool,
    ) -> bool {
        let (Some(talk_wnd), Some(talk)) = (self.get_talk_wnd(), talk) else {
            return false;
        };
        self.release_weapon();
        if self.is_inventory_shown() {
            self.stop(&self.actor_menu);
        }
        if self.is_pda_shown() {
            self.stop(&self.pda);
        }
        talk_wnd.set_talk(Some(talk), our_name, others_name, break_disabled, trade);
        if !self.is_talk_shown() {
            self.holder.start_dialog(&talk_wnd, true);
        }
        true
    }

    /// News the actor received (`CUIMainIngameWnd::ReceiveNews`) goes onto the
    /// HUD's message list for its show time.
    pub fn add_news(&self, news: &GameNews) {
        if let Some(messages) = self.get_messages() {
            messages.add_news(news);
        }
    }

    pub fn hide_talk(&self) {
        let Some(talk_wnd) = self.get_talk_wnd() else {
            return;
        };
        if self.is_talk_shown() {
            self.holder.stop_dialog(&*talk_wnd);
        }
        talk_wnd.set_talk(None, "", "", false, false);
    }

    /// Lets go of the weapon's trigger and zoom (a dialog or the menu takes the
    /// keys).
    pub fn release_weapon(&self) {
        // A dialog over the game takes the keys, so the trigger and the zoom let go
        // (X-Ray's `IR_OnDeactivate`).
        let Some(actor) = self.get_actor() else {
            return;
        };
        actor.borrow_mut().release_weapon();
    }

    pub fn is_search_shown(&self) -> bool {
        self.is_inventory_shown()
            && self
                .get_actor_menu()
                .is_some_and(|m| m.search_partner().is_some())
    }

    pub fn is_trade_shown(&self) -> bool {
        self.is_inventory_shown()
            && self
                .get_actor_menu()
                .is_some_and(|m| m.trade_partner().is_some())
    }

    pub fn is_upgrade_shown(&self) -> bool {
        self.is_inventory_shown()
            && self
                .get_actor_menu()
                .is_some_and(|m| m.upgrade_partner().is_some())
    }

    fn inventory_key(&self) -> Option<i32> {
        let bindings = self.bindings.borrow().clone();
        bindings.map(|b| b.borrow().key("inventory", 0))
    }

    /// Shows the trade window with a trader (`CUIGameSP::StartTrade`, the talk
    /// window's Trade button), over the talk when one is on, which is there again
    /// when the trade closes.
    pub fn show_trade(&self, partner: Option<Rc<dyn TradePartner>>) {
        let (Some(actor_menu), Some(partner)) = (self.get_actor_menu(), partner) else {
            return;
        };
        if self.is_inventory_shown() {
            self.holder.stop_dialog(&*actor_menu);
        }
        if self.is_pda_shown() {
            self.stop(&self.pda);
        }
        self.release_weapon();
        if actor_menu.search_partner().is_some() {
            actor_menu.set_search(None);
            call(&self.on_search_closed);
        }
        if actor_menu.upgrade_partner().is_some() {
            actor_menu.set_upgrade(None);
            call(&self.on_upgrade_closed);
        }
        actor_menu.set_trade(Some(partner));
        // A deal that can't be made says so on the HUD for two seconds
        // (`CUIActorMenu::ShowMessage`).
        let this = self.this.clone();
        *actor_menu.am().show_message.borrow_mut() =
            Some(Rc::new(move |_: &str, custom_static: &str| {
                let Some(this) = this.upgrade() else { return };
                let message = this.add_custom_static(custom_static, true);
                message.end_time.set(this.time_global_seconds() + 2.0);
            }));
        if let Some(key) = self.inventory_key() {
            actor_menu.am().inventory_key.set(key);
        }
        // Over the talk, which stays under it.
        self.holder.start_dialog(&actor_menu, true);
    }

    /// Shows the search window on a body or a box (`CUIGameSP::StartCarBody`).
    pub fn show_search(&self, partner: Option<Rc<dyn SearchPartner>>) {
        let (Some(actor_menu), Some(partner)) = (self.get_actor_menu(), partner) else {
            return;
        };
        if self.is_inventory_shown() {
            self.show_inventory(false);
        }
        if actor_menu.trade_partner().is_some() {
            actor_menu.set_trade(None);
            call(&self.on_trade_closed);
        }
        if actor_menu.upgrade_partner().is_some() {
            actor_menu.set_upgrade(None);
            call(&self.on_upgrade_closed);
        }
        actor_menu.set_search(Some(partner));
        self.show_inventory(true);
    }

    /// Shows the technician upgrade/repair window (`CUIGameSP::StartUpgrade`).
    pub fn show_upgrade(&self, partner: Option<Rc<dyn UpgradePartner>>) {
        let (Some(actor_menu), Some(partner)) = (self.get_actor_menu(), partner) else {
            return;
        };
        if self.is_inventory_shown() {
            self.holder.stop_dialog(&*actor_menu);
        }
        if self.is_pda_shown() {
            self.stop(&self.pda);
        }
        self.release_weapon();
        if actor_menu.search_partner().is_some() {
            actor_menu.set_search(None);
            call(&self.on_search_closed);
        }
        if actor_menu.trade_partner().is_some() {
            actor_menu.set_trade(None);
            call(&self.on_trade_closed);
        }
        actor_menu.set_upgrade(Some(partner));
        if let Some(key) = self.inventory_key() {
            actor_menu.am().inventory_key.set(key);
        }
        self.holder.start_dialog(&actor_menu, true);
    }

    pub fn show_inventory(&self, show: bool) {
        let Some(actor_menu) = self.get_actor_menu() else {
            return;
        };
        if show == self.is_inventory_shown() {
            return;
        }
        if show {
            self.release_weapon();
            if self.is_pda_shown() {
                self.stop(&self.pda);
            }
            if let Some(key) = self.inventory_key() {
                actor_menu.am().inventory_key.set(key);
            }
            self.holder.start_dialog(&actor_menu, true);
        } else {
            self.holder.stop_dialog(&*actor_menu);
        }
    }

    pub fn show_pda(&self, show: bool, tab: &str) {
        let Some(pda) = self.get_pda() else { return };
        if show {
            self.release_weapon();
        }
        if !show {
            if self.is_pda_shown() {
                self.holder.stop_dialog(&*pda);
            }
            return;
        }
        if self.is_inventory_shown() {
            self.stop(&self.actor_menu);
        }
        pda.pda().close_keys.borrow_mut().clear();
        let bindings = self.bindings.borrow().clone();
        if let Some(bindings) = bindings {
            let bindings = bindings.borrow();
            for action in ["active_jobs", "map", "contacts"] {
                for slot in 0..2 {
                    let k = bindings.key(action, slot);
                    if k != 0 {
                        pda.pda().close_keys.borrow_mut().push(k);
                    }
                }
            }
        }
        pda.set_active_pda_tab(tab);
        if !self.is_pda_shown() {
            self.holder.start_dialog(&pda, true);
        }
    }

    /// A key pressed in the game (with no dialog open, or with one, which gets it
    /// first). Opens and closes the dialogs, uses the quick slots, and picks the
    /// slot in hand. Returns true if the UI took it.
    pub fn on_game_key(&self, dik: i32, down: bool) -> bool {
        // An open dialog takes the key first (Escape and its own key close it).
        if self.any_dialog() {
            self.holder.on_key(dik, down);
            return true;
        }
        let Some(bindings) = self.bindings.borrow().clone() else {
            return false;
        };
        let action = bindings.borrow().bind_of_key(dik);
        let actor = self.get_actor();
        // The weapon's keys work held (`CActor::IR_OnKeyboardPress` and `Release`:
        // kWPN_FIRE, kWPN_ZOOM).
        if let (Some(actor), true) = (&actor, action == "wpn_fire" || action == "wpn_zoom") {
            actor.borrow_mut().weapon_key(&action, down);
            return true;
        }
        // kSCORES: the active task over the screen while the key is held.
        if action == "scores" {
            self.show_task(down);
            return true;
        }
        if !down {
            return false;
        }
        if action == "inventory" {
            self.show_inventory(true);
            return true;
        }
        if action == "active_jobs" {
            self.show_pda(true, "eptTasks");
            return true;
        }
        if action == "map" {
            let tab = if self.get_pda().is_some_and(|p| p.pda().is_soc_mode()) {
                "eptMap"
            } else {
                "eptTasks"
            };
            self.show_pda(true, tab);
            return true;
        }
        if action == "contacts" {
            let tab = if self.get_pda().is_some_and(|p| p.pda().is_soc_mode()) {
                "eptContacts"
            } else {
                "eptRanking"
            };
            self.show_pda(true, tab);
            return true;
        }
        let Some(actor) = actor else { return false };
        if let Some(number) = action.strip_prefix("quick_use_") {
            let index = strtol(number).0.wrapping_sub(1);
            if (0..4).contains(&index) {
                // `CActor::IR_OnKeyboardPress`: what was used, on the HUD ("Item used: ...").
                let item = actor.borrow().quick_slot_item(index);
                let copy = item.as_ref().map(|i| i.borrow().clone());
                let name = copy
                    .as_ref()
                    .and_then(|item| item.info.as_ref().map(|info| info.name.clone()))
                    .unwrap_or_default();
                if let (Some(copy), Some(on_use_item)) =
                    (copy.as_ref(), self.on_use_item.borrow().clone())
                {
                    on_use_item(copy);
                }
                let used = actor.borrow_mut().use_quick_slot(index);
                if used {
                    let message = self.add_custom_static("item_used", true);
                    let strings = has_ui();
                    let text = |id: &str| {
                        if strings {
                            translate(id)
                        } else {
                            id.to_string()
                        }
                    };
                    message
                        .wnd
                        .set_text(&format!("{}: {}", text("st_item_used"), text(&name)));
                    if message.end_time.get() < 0.0 {
                        // The older games' layout gives it no ttl.
                        message.end_time.set(self.time_global_seconds() + 3.0);
                    }
                }
            }
            return true;
        }
        if action == "use" {
            call(&self.on_use);
            return true;
        }
        if action == "night_vision" {
            call(&self.on_night_vision);
            return true;
        }
        // kWPN_1..6, kWPN_RELOAD and the fire modes.
        actor.borrow_mut().weapon_key(&action, true)
    }

    /// Runs a frame: the HUD (unless a dialog covers it) and the open dialogs.
    pub fn on_frame(&self) {
        // A search that has closed (its Back button, Escape, a talk or the PDA over
        // it): the window is the inventory again the next time, and the host hears of
        // it once.
        if let Some(actor_menu) = self.get_actor_menu() {
            if actor_menu.search_partner().is_some() && !self.holder.is_dialog_open(&*actor_menu) {
                actor_menu.set_search(None);
                call(&self.on_search_closed);
            }
            if actor_menu.trade_partner().is_some() && !self.holder.is_dialog_open(&*actor_menu) {
                actor_menu.set_trade(None);
                call(&self.on_trade_closed);
            }
            if actor_menu.upgrade_partner().is_some() && !self.holder.is_dialog_open(&*actor_menu) {
                actor_menu.set_upgrade(None);
                call(&self.on_upgrade_closed);
            }
        }
        self.update_scope();
        if let Some(hud) = self.get_hud()
            && self.hud_visible.get()
            && !self.holder.hides_indicators()
        {
            hud.update();
        }
        self.holder.on_frame();
        if let Some(messages) = self.get_messages() {
            messages.update();
        }
        // `CUIGameCustom::OnFrame`: the custom statics past their end time go.
        let now = self.time_global_seconds();
        let statics = self.custom_statics.borrow().clone();
        for s in statics {
            if s.is_actual(now) {
                s.wnd.update();
            } else {
                self.custom_statics
                    .borrow_mut()
                    .retain(|other| !Rc::ptr_eq(other, &s));
                window_destroy(&*s.wnd);
            }
        }
    }

    /// Renders the frame into the draw list.
    pub fn render(&self) {
        // `CUIGameCustom::Render`: the custom statics, then the HUD and the dialogs.
        if self.hud_visible.get() {
            let statics = self.custom_statics.borrow().clone();
            for s in statics {
                s.wnd.draw();
            }
        }
        // `CUIGameCustom::Render`: the item in hand's UI (the scope), under the
        // indicators, which a scope hides.
        let scope_wnd = self.scope_wnd.borrow().clone();
        if let (true, Some(scope_wnd), false) = (
            self.scope_shown.get(),
            scope_wnd,
            self.holder.hides_indicators(),
        ) {
            scope_wnd.draw();
        }
        if let Some(hud) = self.get_hud()
            && self.hud_visible.get()
            && !self.holder.hides_indicators()
            && !self.scope_shown.get()
        {
            hud.draw();
        }
        if let Some(messages) = self.get_messages()
            && self.hud_visible.get()
            && !self.holder.hides_indicators()
        {
            messages.draw();
        }
        self.holder.do_render_dialogs();
    }

    /// Sets the scripts' clock (`time_global`, ms). The custom statics' `m_endTime`
    /// counts in its seconds.
    pub fn set_time_global(&self, ms: u32) {
        self.time_global.set(ms);
    }

    pub fn time_global_seconds(&self) -> f32 {
        self.time_global.get() as f32 / 1000.0
    }

    /// Sets the active tasks for the key that shows them (kSCORES held:
    /// `CUIGameSP::IR_UIOnKeyboardPress`): the storyline task's title as
    /// "main_task" and the additional one's as "secondary_task", and with only one,
    /// its description is the second line. String table ids or texts, or empty for
    /// none.
    pub fn set_active_task_texts(
        &self,
        storyline_title: &str,
        storyline_description: &str,
        additional_title: &str,
        additional_description: &str,
    ) {
        *self.task_title.borrow_mut() = [storyline_title.to_string(), additional_title.to_string()];
        *self.task_description.borrow_mut() = [
            storyline_description.to_string(),
            additional_description.to_string(),
        ];
        if self.task_shown.get() {
            self.show_task(true);
        }
    }

    pub fn is_task_shown(&self) -> bool {
        self.task_shown.get()
    }

    fn show_task(&self, show: bool) {
        // `CUIGameSP`: kSCORES down shows the tasks, and the key let go takes them off
        // (as a talk starting does).
        self.remove_custom_static("main_task");
        self.remove_custom_static("secondary_task");
        self.task_shown.set(show);
        if !show {
            return;
        }
        let text = |id: &str| {
            if has_ui() {
                translate(id)
            } else {
                id.to_string()
            }
        };
        let first = self.add_custom_static("main_task", true);
        let (title, description) = (
            self.task_title.borrow().clone(),
            self.task_description.borrow().clone(),
        );
        let (one, two) = (!title[0].is_empty(), !title[1].is_empty());
        if !one && !two {
            first.wnd.set_text(&text("st_no_active_task"));
            return;
        }
        let shown = usize::from(!one);
        first.wnd.set_text(&text(&title[shown]));
        let second = self.add_custom_static("secondary_task", true);
        second.wnd.set_text(&text(if one && two {
            &title[1]
        } else {
            &description[shown]
        }));
    }

    /// The actor tries to move this frame. When exhausted or carrying too much to
    /// walk, the HUD says so ("cant_walk", "cant_walk_weight"; `CActor::CanMove`).
    pub fn show_move_attempt(&self, wants_to_move: bool) {
        let Some(actor) = self.get_actor() else {
            return;
        };
        let (cant_walk, too_heavy) = {
            let actor = actor.borrow();
            if !wants_to_move || actor.condition.is_dead() {
                return;
            }
            (
                actor.condition.is_cant_walk(),
                actor.inventory.total_weight() > actor.max_carry_weight(),
            )
        };
        if cant_walk {
            self.add_custom_static("cant_walk", true);
        } else if too_heavy {
            self.add_custom_static("cant_walk_weight", true);
        }
    }

    /// Returns whether the scope's picture is over the screen: the actor aims a
    /// weapon whose scope has a texture, and the weapon has finished coming up to
    /// the eye (`CWeapon::ZoomTexture`, `IsRotatingToZoom`). The HUD's indicators
    /// and the hands aren't drawn then (`CWeapon::show_indicators`).
    pub fn is_scope_shown(&self) -> bool {
        self.scope_shown.get()
    }

    pub fn scope_texture(&self) -> String {
        self.scope_texture.borrow().clone()
    }

    fn update_scope(&self) {
        // `CWeapon::render_item_ui_query`: zoomed, with a scope picture, and done
        // turning to the eye.
        let scope = self.get_actor().and_then(|actor| {
            let actor = actor.borrow();
            if actor.condition.is_dead() {
                return None;
            }
            let item = actor.active_item()?;
            let params = actor.weapon.params().filter(|_| {
                actor
                    .weapon
                    .bound_item()
                    .is_some_and(|bound| Rc::ptr_eq(bound, &item))
            })?;
            if !actor.weapon.zoomed() || actor.weapon.gl_mode() {
                return None;
            }
            let addons = item.borrow().addons;
            let scope = params.attached_scope(addons)?;
            Some((scope.texture.clone(), params.zoom_rotate_time))
        });
        let Some((texture, zoom_rotate_time)) =
            scope.filter(|scope| !scope.0.is_empty() && !self.any_dialog())
        else {
            self.scope_shown.set(false);
            self.zoomed_since.set(-1.0);
            return;
        };
        let now = self.time_global_seconds();
        if self.zoomed_since.get() < 0.0 {
            self.zoomed_since.set(now);
        }
        if texture != *self.scope_texture.borrow() || self.scope_wnd.borrow().is_none() {
            *self.scope_texture.borrow_mut() = texture.clone();
            let scope_wnd: Wnd = PlainWindow::new("");
            let old = self.scope_wnd.replace(Some(scope_wnd.clone()));
            if let Some(old) = old {
                window_destroy(&*old);
            }
            if !self.scopes_xml_tried.get() {
                self.scopes_xml_tried.set(true);
                let mut xml = XmlReader::new();
                if with_ui(|ui| ui.load_xml(&mut xml, "scopes.xml", "ui")).unwrap_or(false) {
                    *self.scopes_xml.borrow_mut() = Some(xml);
                }
            }
            let scopes_xml = self.scopes_xml.borrow();
            match scopes_xml
                .as_ref()
                .filter(|xml| xml.navigate_to_node(&texture, 0).is_some())
            {
                Some(xml) => {
                    // `CWeapon::LoadScope`: the window and its statics as scopes.xml lays them out.
                    xml_init::init_window(xml, &texture, 0, &*scope_wnd, false);
                    xml_init::init_auto_static_group(xml, &texture, 0, &*scope_wnd);
                }
                None => {
                    // Shadow of Chernobyl's `CUIStaticItem`: the texture file stretched over the
                    // screen.
                    scope_wnd.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
                    let picture: Wnd = Static::new("CUIStatic");
                    picture.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
                    picture.init_texture(&texture);
                    picture.set_stretch_texture(true);
                    picture.set_auto_delete(true);
                    scope_wnd.attach_child(&picture);
                }
            }
        }
        self.scope_shown
            .set(now - self.zoomed_since.get() >= zoom_rotate_time);
        if self.scope_shown.get() {
            let scope_wnd = self.scope_wnd.borrow().clone();
            if let Some(scope_wnd) = scope_wnd {
                scope_wnd.update();
            }
        }
    }

    /// Shows what the actor's weapon did this frame on the HUD. A jam, or the
    /// trigger pulled on a jammed weapon, shows ui_custom_msgs.xml's "gun_jammed"
    /// for its ttl, once at a time (`CWeaponMagazined::FireStart` and `FireEnd`).
    pub fn show_weapon_frame(&self, misfire: bool, empty_click: bool) {
        if misfire
            || (empty_click
                && self
                    .get_actor()
                    .is_some_and(|actor| actor.borrow().weapon.is_misfire()))
        {
            self.add_custom_static("gun_jammed", true);
        }
    }

    /// `CUIGameCustom::AddCustomStatic`: a new static laid out by
    /// ui_custom_msgs.xml's `id` (its ttl sets the end time). With
    /// `single_instance`, the one already shown is given back instead.
    pub fn add_custom_static(&self, id: &str, single_instance: bool) -> Rc<CustomStatic> {
        if single_instance && let Some(shown) = self.get_custom_static(id) {
            return shown;
        }
        if !self.messages_xml_tried.get() {
            self.messages_xml_tried.set(true);
            let mut xml = XmlReader::new();
            if with_ui(|ui| ui.load_xml(&mut xml, "ui_custom_msgs.xml", "ui")).unwrap_or(false) {
                *self.messages_xml.borrow_mut() = Some(xml);
            }
        }
        let wnd: Wnd = Static::new("CUIStatic");
        wnd.set_window_name(id);
        let s = Rc::new(CustomStatic {
            id: id.to_string(),
            wnd,
            end_time: Cell::new(-1.0),
        });
        if let Some(xml) = self
            .messages_xml
            .borrow()
            .as_ref()
            .filter(|xml| xml.navigate_to_node(id, 0).is_some())
        {
            xml_init::init_static(xml, id, 0, &*s.wnd, false, false);
            let ttl = xml.read_attrib_flt(id, 0, "ttl", -1.0);
            if ttl > 0.0 {
                s.end_time.set(self.time_global_seconds() + ttl);
            }
        }
        self.custom_statics.borrow_mut().push(s.clone());
        s
    }

    /// Returns the first static shown under the id.
    pub fn get_custom_static(&self, id: &str) -> Option<Rc<CustomStatic>> {
        self.custom_statics
            .borrow()
            .iter()
            .find(|s| s.id == id)
            .cloned()
    }

    /// Takes the first static shown under the id off the HUD.
    pub fn remove_custom_static(&self, id: &str) {
        let found = self.custom_statics.borrow().iter().position(|s| s.id == id);
        if let Some(found) = found {
            let s = self.custom_statics.borrow_mut().remove(found);
            window_destroy(&*s.wnd);
        }
    }

    pub fn custom_static_count(&self) -> usize {
        self.custom_statics.borrow().len()
    }
}

impl Drop for GameUi {
    fn drop(&mut self) {
        // The dialogs go before the holder forgets them.
        for d in self.holder.open_dialogs() {
            self.holder.stop_dialog(&*d);
        }
        // Then what the C++ members' destructors take, in their order.
        for slot in [
            &self.messages,
            &self.talk_wnd,
            &self.pda,
            &self.actor_menu,
            &self.hud,
            &self.scope_wnd,
        ] {
            if let Some(w) = slot.borrow_mut().take() {
                window_destroy(&*w);
            }
        }
        for s in self.custom_statics.borrow_mut().drain(..) {
            window_destroy(&*s.wnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::actor::{Actor, ItemRef};
    use crate::game::items::ItemCatalogue;
    use crate::game::weapon::ShooterState;
    use crate::ini::{Ini, NoFiles};
    use crate::ui::core::{Context, FileSystem, UiRef, load_ui};
    use crate::ui::input::KeyBindings;

    fn ui_with(files: &'static [(&'static str, &'static str)]) -> UiRef {
        let fs = FileSystem {
            read: Rc::new(move |path: &str| {
                files.iter().find(|f| f.0 == path).map(|f| f.1.to_string())
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        ctx
    }

    fn actor_of(ltx: &str) -> ActorRef {
        let catalogue = Rc::new(ItemCatalogue::new(Some(Rc::new(Ini::parse(
            ltx, "", &NoFiles,
        )))));
        let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
        actor.borrow_mut().new_game(&catalogue, None);
        actor
    }

    #[test]
    fn the_huds_messages_come_and_go() {
        // The HUD's messages (`get_hud():AddCustomStatic`): laid out by
        // ui_custom_msgs.xml, and gone at their ttl.
        let _ctx = ui_with(&[(
            "configs/ui/ui_custom_msgs.xml",
            "<w><cs_radiation_danger x=\"10\" y=\"20\" width=\"100\" height=\"20\" ttl=\"3\"><text font=\"letterica18\"/></cs_radiation_danger>\
             <main_task x=\"5\" y=\"6\" width=\"50\" height=\"10\"/>\
             <gun_jammed x=\"200\" y=\"70\" width=\"600\" height=\"50\" ttl=\"3\"><text font=\"graffiti32\" align=\"c\">gun_jammed</text></gun_jammed></w>",
        )]);
        let game = GameUi::new();
        game.set_time_global(10000);
        let danger = game.add_custom_static("cs_radiation_danger", true);
        assert!(
            danger.wnd.get_wnd_pos().x == 10.0 && danger.end_time.get() == 13.0,
            "a custom static from ui_custom_msgs.xml ends at its ttl"
        );
        assert!(
            Rc::ptr_eq(
                &game.add_custom_static("cs_radiation_danger", true),
                &danger
            ) && Rc::ptr_eq(
                &game.get_custom_static("cs_radiation_danger").unwrap(),
                &danger
            ),
            "a single-instance custom static is shown once"
        );
        let task = game.add_custom_static("main_task", false);
        assert!(
            task.end_time.get() < 0.0 && game.custom_static_count() == 2,
            "a custom static without a ttl stays"
        );
        game.set_time_global(13500);
        game.on_frame();
        assert!(
            game.get_custom_static("cs_radiation_danger").is_none()
                && Rc::ptr_eq(&game.get_custom_static("main_task").unwrap(), &task),
            "a custom static past its end time goes"
        );
        game.remove_custom_static("main_task");
        assert_eq!(
            game.custom_static_count(),
            0,
            "RemoveCustomStatic takes it off"
        );

        // The tasks' key: the storyline task and the additional one while it's held.
        let keys: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
        keys.borrow_mut().bind("scores", 0x0F, 0);
        game.set_bindings(Some(keys));
        game.set_active_task_texts(
            "Find the helicopters",
            "Three of them fell on Zaton",
            "",
            "",
        );
        assert!(
            game.on_game_key(0x0F, true) && game.is_task_shown(),
            "the tasks' key shows the active task"
        );
        assert!(
            game.get_custom_static("main_task").unwrap().wnd.get_text() == "Find the helicopters"
                && game
                    .get_custom_static("secondary_task")
                    .unwrap()
                    .wnd
                    .get_text()
                    == "Three of them fell on Zaton",
            "... and its description"
        );
        game.set_active_task_texts("Find the helicopters", "", "Find Tremor", "");
        assert_eq!(
            game.get_custom_static("secondary_task")
                .unwrap()
                .wnd
                .get_text(),
            "Find Tremor",
            "with two tasks the second line is the additional one"
        );
        assert!(
            game.on_game_key(0x0F, false)
                && !game.is_task_shown()
                && game.custom_static_count() == 0,
            "letting the key go takes the task off"
        );
        assert!(
            !game.on_game_key(0x1E, true),
            "a key bound to nothing is not the UI's"
        );
        game.set_bindings(None);
        assert!(!game.on_game_key(0x0F, true), "without bindings no key is");

        // The actor's weapon jamming says so for the message's ttl, and a plain empty
        // click doesn't.
        game.show_weapon_frame(false, true);
        assert_eq!(
            game.custom_static_count(),
            0,
            "an empty click without a jam shows nothing"
        );
        game.show_weapon_frame(true, false);
        assert_eq!(
            game.get_custom_static("gun_jammed").unwrap().end_time.get(),
            16.5,
            "a jam shows gun_jammed for its ttl"
        );
        game.show_weapon_frame(true, false);
        assert_eq!(
            game.custom_static_count(),
            1,
            "gun_jammed is shown once at a time"
        );
        game.set_time_global(17000);
        game.on_frame();
        assert_eq!(game.custom_static_count(), 0, "gun_jammed goes at its ttl");
    }

    #[test]
    fn the_scope_is_over_the_screen_while_aiming() {
        // The scope's picture over the screen while aiming (`CWeapon::m_UIScope`,
        // scopes.xml).
        let ctx = ui_with(&[(
            "configs/ui/scopes.xml",
            "<w><wpn_crosshair x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\" stretch=\"1\"><texture>wpn_crosshair</texture></auto_static></wpn_crosshair></w>",
        )]);
        let actor = actor_of(
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 30\n\
             [wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nammo_class = ammo_545\nzoom_enabled = true\nzoom_rotate_time = 0.25\n\
             scope_status = 2\nscope_zoom_factor = 50\nscopes_sect = scope_ak\n[scope_ak]\nscope_name = wpn_addon_scope\n[wpn_addon_scope]\nscope_texture = wpn_crosshair\nscope_zoom_factor = 20\n",
        );
        let rifle = actor.borrow_mut().inventory.add("wpn_ak", true).unwrap();
        let slot = rifle.borrow().slot;
        actor.borrow_mut().select_slot(slot);
        actor.borrow_mut().update_weapon(
            0.016,
            &[0.0, 1.6, 0.0],
            &[0.0, 0.0, 1.0],
            &ShooterState::default(),
            true,
            0.0,
        );
        let game = GameUi::new();
        game.init();
        game.set_actor(Some(actor.clone()));
        game.set_time_global(1000);
        actor.borrow_mut().weapon.set_zoomed(true);
        game.on_frame();
        assert!(
            !game.is_scope_shown(),
            "no picture without a scope on the weapon"
        );
        rifle.borrow_mut().addons = 1;
        game.on_frame();
        assert!(
            !game.is_scope_shown() && game.scope_texture() == "wpn_crosshair",
            "the picture waits for the weapon to come up to the eye"
        );
        game.set_time_global(1300);
        game.on_frame();
        assert!(
            game.is_scope_shown(),
            "aiming a scoped weapon shows the scope's picture"
        );
        ctx.borrow_mut().draw.clear();
        game.render();
        assert!(
            ctx.borrow()
                .draw
                .quads
                .iter()
                .any(|q| q.texture.contains("wpn_crosshair")),
            "scopes.xml's static is drawn"
        );
        actor.borrow_mut().weapon.set_zoomed(false);
        game.on_frame();
        assert!(
            !game.is_scope_shown(),
            "lowering the weapon takes the picture off"
        );
    }

    struct Nobody;

    impl SearchPartner for Nobody {
        fn name(&self) -> String {
            String::new()
        }
        fn community(&self) -> String {
            String::new()
        }
        fn icon(&self) -> String {
            String::new()
        }
        fn person(&self) -> bool {
            false
        }
        fn items(&self) -> Vec<ItemRef> {
            Vec::new()
        }
        fn take(&self, _item: &ItemRef) {}
        fn give(&self, _item: &ItemRef) -> bool {
            false
        }
    }

    impl TradePartner for Nobody {
        fn name(&self) -> String {
            String::new()
        }
        fn community(&self) -> String {
            String::new()
        }
        fn icon(&self) -> String {
            String::new()
        }
        fn items(&self) -> Vec<ItemRef> {
            Vec::new()
        }
        fn money(&self) -> i32 {
            0
        }
        fn price(&self, _item: &ItemRef, _they_buy: bool) -> i32 {
            0
        }
        fn buys(&self, _item: &ItemRef) -> bool {
            false
        }
        fn weight(&self) -> f32 {
            0.0
        }
        fn max_weight(&self) -> f32 {
            0.0
        }
        fn perform(
            &self,
            _from_actor: &[ItemRef],
            _to_actor: &[ItemRef],
            _actor_gets: i32,
            _actor_pays: i32,
        ) {
        }
    }

    #[test]
    fn the_games_keys_open_and_close_its_windows() {
        let _ctx = ui_with(&[
            (
                "configs/ui/actor_menu.xml",
                "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\"/></w>",
            ),
            (
                "configs/ui/pda.xml",
                "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/></w>",
            ),
            (
                "configs/ui/ui_custom_msgs.xml",
                "<w><item_used x=\"0\" y=\"0\" width=\"300\" height=\"20\"/></w>",
            ),
        ]);
        let actor = actor_of(
            "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[bread]\nclass = S_FOOD\ninv_grid_x = 4\neat_satiety = 0.2\n[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 30\n[wpn_pm]\nclass = WP_PM\ninv_grid_x = 6\nslot = 1\nrpm = 300\nammo_mag_size = 8\nammo_class = ammo_9x18\nzoom_enabled = true\n",
        );
        actor.borrow_mut().inventory.add("bread", false);
        actor.borrow_mut().quick_slots[1] = "bread".to_string();
        let keys: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
        for (action, dik) in [
            ("inventory", 0x17),
            ("active_jobs", 0x19),
            ("quick_use_2", 0x3C),
            ("wpn_2", 0x03),
            ("use", 0x21),
            ("wpn_zoom", 0x2C),
        ] {
            keys.borrow_mut().bind(action, dik, 0);
        }
        let game = GameUi::new();
        assert!(
            !game.init(),
            "no maingame.xml: no HUD, but the dialogs there are layouts for"
        );
        assert!(
            game.get_hud().is_some()
                && game.get_actor_menu().is_some()
                && game.get_pda().is_some()
                && game.get_talk_wnd().is_none()
                && game.get_messages().is_none()
        );
        game.set_actor(Some(actor.clone()));
        game.set_bindings(Some(keys));
        let closed = Rc::new(Cell::new((0, 0)));
        let (search_closed, trade_closed) = (closed.clone(), closed.clone());
        *game.on_search_closed.borrow_mut() = Some(Rc::new(move || {
            search_closed.set((search_closed.get().0 + 1, search_closed.get().1))
        }));
        *game.on_trade_closed.borrow_mut() = Some(Rc::new(move || {
            trade_closed.set((trade_closed.get().0, trade_closed.get().1 + 1))
        }));
        let used = Rc::new(Cell::new(0));
        let uses = used.clone();
        *game.on_use.borrow_mut() = Some(Rc::new(move || uses.set(uses.get() + 1)));

        // With nothing open the keys are the game's.
        assert!(
            game.on_game_key(0x21, true) && used.get() == 1 && !game.on_game_key(0x21, false),
            "the use key, when pressed"
        );
        assert!(
            game.on_game_key(0x3C, true) && actor.borrow().inventory.count() == 0,
            "a quick slot's key uses its item"
        );
        assert_eq!(
            game.get_custom_static("item_used").unwrap().wnd.get_text(),
            "st_item_used: bread",
            "... and the HUD says which"
        );
        assert_eq!(
            game.get_custom_static("item_used").unwrap().end_time.get(),
            3.0,
            "for three seconds where the layout gives no time"
        );
        let gun = actor.borrow_mut().inventory.add("wpn_pm", true).unwrap();
        assert!(
            game.on_game_key(0x03, true) && actor.borrow().active_slot == gun.borrow().slot,
            "a weapon's key takes it in hand"
        );
        actor.borrow_mut().update_weapon(
            0.016,
            &[0.0, 1.6, 0.0],
            &[0.0, 0.0, 1.0],
            &ShooterState::default(),
            true,
            0.0,
        );
        assert!(
            game.on_game_key(0x2C, true)
                && actor.borrow().weapon.zoomed()
                && game.on_game_key(0x2C, false)
                && !actor.borrow().weapon.zoomed(),
            "the zoom key works held"
        );

        // The inventory's key opens it. Once open, it takes every key, and its own
        // closes it.
        actor.borrow_mut().weapon.set_zoomed(true);
        assert!(
            game.on_game_key(0x17, true)
                && game.is_inventory_shown()
                && game.any_dialog()
                && !actor.borrow().weapon.zoomed(),
            "the inventory opens and the weapon lets go"
        );
        assert!(
            game.on_game_key(0x21, true) && used.get() == 1,
            "an open dialog takes the keys"
        );
        assert!(
            game.on_game_key(0x17, true) && !game.is_inventory_shown(),
            "its key closes it"
        );
        // The PDA closes the inventory, and its own keys close it.
        game.show_inventory(true);
        assert!(
            game.on_game_key(0x01, true) && !game.any_dialog(),
            "Escape closes the inventory"
        );
        assert!(game.on_game_key(0x19, true) && game.is_pda_shown());
        game.show_inventory(true);
        assert!(
            game.is_inventory_shown() && !game.is_pda_shown(),
            "one of the two at a time"
        );
        game.show_pda(true, "eptTasks");
        assert!(
            game.is_pda_shown()
                && !game.is_inventory_shown()
                && game.on_game_key(0x19, true)
                && !game.is_pda_shown(),
            "the PDA's key closes it"
        );

        // A search closes however it does, and the host hears of it once.
        let nobody = Rc::new(Nobody);
        game.show_search(Some(nobody.clone()));
        game.on_frame();
        assert!(game.is_search_shown() && !game.is_trade_shown() && closed.get() == (0, 0));
        game.show_inventory(false);
        game.on_frame();
        game.on_frame();
        assert!(
            closed.get() == (1, 0)
                && !game.is_search_shown()
                && game.get_actor_menu().unwrap().search_partner().is_none(),
            "closing ends the search, told once"
        );
        game.show_inventory(true);
        assert!(
            game.is_inventory_shown() && !game.is_search_shown(),
            "the next opening is the inventory"
        );
        // A trade takes the search's place.
        game.show_search(Some(nobody.clone()));
        game.show_trade(Some(nobody.clone()));
        assert!(game.is_trade_shown() && !game.is_search_shown() && closed.get() == (2, 0));
        game.on_game_key(0x01, true);
        game.on_frame();
        assert!(
            closed.get() == (2, 1) && !game.any_dialog(),
            "closing ends the trade, told once"
        );
    }
}
