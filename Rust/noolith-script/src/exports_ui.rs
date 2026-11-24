//! The UI as the scripts see it, the exports of `ScriptUi.cpp` (OpenXRay
//! xrUICore/ui_export_script.cpp, xrGame/ui_export_script.cpp,
//! xrGame/ui/UIScriptWnd_script.cpp and xrGame/ScriptXMLInit.cpp): `CUIWindow`
//! and the controls, `CScriptXmlInit`, `CUIScriptWnd` (the dialogs the scripts
//! derive from), the HUD's messages and `get_hud`, `ui_events`, the keys, the
//! main menu's classes and the options, on the data crate's UI
//! (`noolith_data::ui`).
//!
//! A window is the data crate's `Wnd`, shared, and the scripts' object of it is
//! a `WndHandle` under the class the engine gives it. Each class is its own
//! Rust type handing out the same handle, and what a class can do is asked of
//! the window's class data, as the C++'s `dynamic_cast` does.
//!
//! A window a script makes from `CUIWindow`, `CUIScriptWnd` or `CUIListBoxItem`
//! (the classes luabind wraps for the scripts to derive from) is found again as
//! the script's own object when the engine hands it back. A `CUIScriptWnd`'s
//! `OnKeyboard`, `Update` and `Dispatch` are the script's.

use crate::alife::{Arg, Given, Wanted};
use crate::engine::{Core, LogLevel, core_of};
use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::exports_game::namespace_function;
use crate::ffi::*;
use crate::math::{Frect, Fvector2};
use crate::state::{Lua, Stack, Value};
use crate::ui::CorePtr;
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::ui::controls::*;
use noolith_data::ui::core::{Font, Rect, Vec2, color_argb, with_ui};
use noolith_data::ui::dialog::*;
use noolith_data::ui::game::{CustomStatic, GameUi};
use noolith_data::ui::input::{KeyBindings, all_keys};
use noolith_data::ui::key_binding::{KeyBinding, KeyBindingExt};
use noolith_data::ui::main_menu::{MMShniaga, MenuGameState, PageId, ShniagaData, ShniagaExt};
use noolith_data::ui::pda::FactionStateView;
use noolith_data::ui::window::*;
use noolith_data::ui::xml::XmlReader;
use noolith_data::ui::xml_init;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ffi::{CStr, c_int};
use std::rc::Rc;

/// A window for the scripts, whatever its class.
pub struct WndHandle(pub Wnd);

impl ScriptClass for WndHandle {}

/// The classes the scripts see windows as.
pub mod class {
    pub const WINDOW: u16 = 0;
    pub const STATIC: u16 = 1;
    pub const BUTTON: u16 = 2;
    pub const BUTTON_3T: u16 = 3;
    pub const CHECK_BUTTON: u16 = 4;
    pub const TAB_CONTROL: u16 = 5;
    pub const SCROLL_VIEW: u16 = 6;
    pub const LIST_BOX_ITEM: u16 = 7;
    pub const LIST_BOX: u16 = 8;
    pub const FRAME_WINDOW: u16 = 9;
    pub const FRAME_LINE: u16 = 10;
    pub const EDIT_BOX: u16 = 11;
    pub const COMBO_BOX: u16 = 12;
    pub const TRACK_BAR: u16 = 13;
    pub const PROGRESS_BAR: u16 = 14;
    pub const DIALOG_WND: u16 = 15;
    pub const MESSAGE_BOX_EX: u16 = 16;
    pub const SCRIPT_WND: u16 = 17;
    pub const SHNIAGA: u16 = 18;
    pub const LIST_WND: u16 = 19;
    pub const LIST_ITEM: u16 = 20;
    pub const LIST_ITEM_EX: u16 = 21;
}

/// A window under one of the classes.
pub struct Ui<const K: u16>(WndHandle);

impl<const K: u16> ScriptClass for Ui<K> {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<WndHandle>()).then_some(&self.0 as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<WndHandle>()).then_some(&mut self.0 as &mut dyn Any)
    }
}

/// `CUILines`: a static's text.
pub struct LinesHandle(Wnd);

impl ScriptClass for LinesHandle {}

/// `CGameFont`.
pub struct FontHandle(Rc<Font>);

impl ScriptClass for FontHandle {}

/// `TEX_INFO`.
#[derive(Clone, Default)]
pub struct TexInfo {
    file: String,
    rect: Frect,
}

impl ScriptClass for TexInfo {}

/// `CDialogHolder`.
pub struct HolderHandle(Rc<DialogHolder>);

impl ScriptClass for HolderHandle {}

/// `CUIGameCustom` (a `CDialogHolder`).
pub struct GameUiHandle {
    game: Rc<GameUi>,
    holder: HolderHandle,
}

impl ScriptClass for GameUiHandle {
    fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
        (wanted == TypeId::of::<HolderHandle>()).then_some(&self.holder as &dyn Any)
    }
    fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
        (wanted == TypeId::of::<HolderHandle>()).then_some(&mut self.holder as &mut dyn Any)
    }
}

/// `SDrawStaticStruct`.
pub struct CustomStaticHandle(Rc<CustomStatic>);

impl ScriptClass for CustomStaticHandle {}

/// `CScriptXmlInit`.
#[derive(Default)]
pub struct XmlInitHandle {
    xml: Rc<RefCell<XmlReader>>,
}

impl ScriptClass for XmlInitHandle {}

/// The main menu's classes: `CMainMenu` and what it hands out, which do nothing
/// in a single player game.
pub struct MainMenuHandle;
impl ScriptClass for MainMenuHandle {}
pub struct LoginManager;
impl ScriptClass for LoginManager {}
pub struct AccountManager;
impl ScriptClass for AccountManager {}
pub struct ProfileStore;
impl ScriptClass for ProfileStore {}
pub struct PatchProgress;
impl ScriptClass for PatchProgress {}
/// `COptionsManager`.
pub struct OptionsHandle;
impl ScriptClass for OptionsHandle {}
/// `ui_events`, `DIK_keys` and `key_bindings`: constants only.
pub struct UiEvents;
impl ScriptClass for UiEvents {}
pub struct DikKeys;
impl ScriptClass for DikKeys {}
pub struct KeyBindingsTable;
impl ScriptClass for KeyBindingsTable {}
pub struct FontClass;
impl ScriptClass for FontClass {}

/// Clear Sky's `FactionState` passed into `pda.fill_faction_state`.
#[derive(Clone, Default)]
pub struct ScriptFactionState(pub Rc<RefCell<FactionStateView>>);
impl ScriptClass for ScriptFactionState {}

const WINDOWS_TABLE: &CStr = c"noolith.ui_windows";

/// Pushes the registry's table of the scripts' own windows (weak values).
unsafe fn windows_table(l: *mut lua_State) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        lua_getfield(l, LUA_REGISTRYINDEX, WINDOWS_TABLE.as_ptr());
        if lua_istable(l, -1) {
            return;
        }
        lua_pop(l, 1);
        lua_newtable(l);
        lua_newtable(l);
        lua_pushstring(l, c"v".as_ptr());
        lua_setfield(l, -2, c"__mode".as_ptr());
        lua_setmetatable(l, -2);
        lua_pushvalue(l, -1);
        lua_setfield(l, LUA_REGISTRYINDEX, WINDOWS_TABLE.as_ptr());
    }
}

/// The script object being made (at 1) is the window's from now on.
fn remember(stack: &Stack, window: &dyn Window) {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        windows_table(l);
        lua_pushnumber(l, window.base().id() as f64);
        lua_pushvalue(l, 1);
        lua_rawset(l, -3);
        lua_pop(l, 1);
    }
}

/// Pushes the script's own object of a window it made. Returns false, with
/// nothing pushed, for any other.
unsafe fn push_own(l: *mut lua_State, window: &dyn Window) -> bool {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        windows_table(l);
        lua_pushnumber(l, window.base().id() as f64);
        lua_rawget(l, -2);
        lua_remove(l, -2);
        if lua_isnil(l, -1) {
            lua_pop(l, 1);
            return false;
        }
        true
    }
}

fn push_class(stack: &mut Stack, window: Wnd, kind: u16) -> Result<(), String> {
    let h = WndHandle(window);
    match kind {
        class::STATIC => stack.push_object(Ui::<{ class::STATIC }>(h)),
        class::BUTTON => stack.push_object(Ui::<{ class::BUTTON }>(h)),
        class::BUTTON_3T => stack.push_object(Ui::<{ class::BUTTON_3T }>(h)),
        class::CHECK_BUTTON => stack.push_object(Ui::<{ class::CHECK_BUTTON }>(h)),
        class::TAB_CONTROL => stack.push_object(Ui::<{ class::TAB_CONTROL }>(h)),
        class::SCROLL_VIEW => stack.push_object(Ui::<{ class::SCROLL_VIEW }>(h)),
        class::LIST_BOX_ITEM => stack.push_object(Ui::<{ class::LIST_BOX_ITEM }>(h)),
        class::LIST_BOX => stack.push_object(Ui::<{ class::LIST_BOX }>(h)),
        class::FRAME_WINDOW => stack.push_object(Ui::<{ class::FRAME_WINDOW }>(h)),
        class::FRAME_LINE => stack.push_object(Ui::<{ class::FRAME_LINE }>(h)),
        class::EDIT_BOX => stack.push_object(Ui::<{ class::EDIT_BOX }>(h)),
        class::COMBO_BOX => stack.push_object(Ui::<{ class::COMBO_BOX }>(h)),
        class::TRACK_BAR => stack.push_object(Ui::<{ class::TRACK_BAR }>(h)),
        class::PROGRESS_BAR => stack.push_object(Ui::<{ class::PROGRESS_BAR }>(h)),
        class::DIALOG_WND => stack.push_object(Ui::<{ class::DIALOG_WND }>(h)),
        class::MESSAGE_BOX_EX => stack.push_object(Ui::<{ class::MESSAGE_BOX_EX }>(h)),
        class::SCRIPT_WND => stack.push_object(Ui::<{ class::SCRIPT_WND }>(h)),
        class::SHNIAGA => stack.push_object(Ui::<{ class::SHNIAGA }>(h)),
        class::LIST_WND => stack.push_object(Ui::<{ class::LIST_WND }>(h)),
        class::LIST_ITEM => stack.push_object(Ui::<{ class::LIST_ITEM }>(h)),
        class::LIST_ITEM_EX => stack.push_object(Ui::<{ class::LIST_ITEM_EX }>(h)),
        _ => stack.push_object(Ui::<{ class::WINDOW }>(h)),
    }
}

/// Pushes a window as the class a C++ function returns it as (nil for none):
/// the script's own object if a script made it.
pub(crate) fn push_window(
    stack: &mut Stack,
    window: Option<Wnd>,
    kind: u16,
) -> Result<i32, String> {
    match window {
        None => stack.push(&Value::Nil),
        Some(window) => {
            // SAFETY: the state that called this function, live while the function runs.
            if !unsafe { push_own(stack.l, &*window) } {
                push_class(stack, window, kind)?;
            }
        }
    }
    Ok(1)
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn core<'a>(stack: &Stack) -> Result<&'a Core, String> {
    // SAFETY: the state that called this function, live while the function runs.
    unsafe { core_of(stack.l) }.ok_or_else(|| QUIET.to_string())
}

/// Returns the window at `index`.
fn window_at(stack: &Stack, index: i32) -> Result<Wnd, String> {
    stack.with(index, |h: &WndHandle| h.0.clone()).map_err(q)
}

fn this(stack: &Stack) -> Result<Wnd, String> {
    window_at(stack, 1)
}

/// Returns the window at 1 if it is of the class whose data is `D`.
fn this_of<D: 'static>(stack: &Stack) -> Result<Wnd, String> {
    let window = this(stack)?;
    if try_data::<D>(&*window).is_some() {
        Ok(window)
    } else {
        Err(QUIET.to_string())
    }
}

/// A window handed to the engine's functions (`AttachChild`, `AddWindow`, ...).
/// A script's own keeps its script object while the window has a parent
/// (luabind's `adopt`). Returns None if it isn't a window.
fn adopt(stack: &Stack, index: i32) -> Option<Wnd> {
    let window = window_at(stack, index).ok()?;
    // SAFETY: the state that called this function, live while the function runs.
    unsafe {
        let l = stack.l;
        if push_own(l, &*window) {
            let own = lua_rawequal(l, -1, index) != 0;
            lua_pop(l, 1);
            if own && let Some(core) = core_of(l) {
                let mut adopted = core.ui_state.adopted.borrow_mut();
                if !adopted.iter().any(|(w, _)| {
                    w.upgrade()
                        .is_some_and(|w| w.base().id() == window.base().id())
                }) {
                    lua_pushvalue(l, index);
                    adopted.push((Rc::downgrade(&window), luaL_ref(l, LUA_REGISTRYINDEX)));
                }
            }
        }
    }
    Some(window)
}

fn text_of(stack: &Stack, index: i32) -> String {
    stack.string_lenient(index)
}

fn number_at(stack: &Stack, index: i32) -> f32 {
    stack.number_lenient(index) as f32
}

fn int_at(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn color_at(stack: &Stack, index: i32) -> u32 {
    f64_to_u32(stack.number_lenient(index))
}

fn text_color_at(stack: &Stack, index: i32) -> u32 {
    if stack.top() >= index + 3 {
        color_argb(
            color_at(stack, index) & 0xFF,
            color_at(stack, index + 1) & 0xFF,
            color_at(stack, index + 2) & 0xFF,
            color_at(stack, index + 3) & 0xFF,
        )
    } else {
        color_at(stack, index)
    }
}

fn nothing() -> Result<i32, String> {
    Ok(0)
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn text(stack: &mut Stack, value: String) -> Result<i32, String> {
    stack.push(&Value::Str(value));
    Ok(1)
}

fn frect(stack: &mut Stack, r: Rect) -> Result<i32, String> {
    stack.push_object(Frect {
        x1: r.x1,
        y1: r.y1,
        x2: r.x2,
        y2: r.y2,
    })?;
    Ok(1)
}

fn rect_at(stack: &Stack, index: i32) -> Result<Rect, String> {
    let r = stack.get::<Frect>(index).map_err(q)?;
    Ok(Rect::new(r.x1, r.y1, r.x2, r.y2))
}

fn vector2(stack: &mut Stack, v: Vec2) -> Result<i32, String> {
    stack.push_object(Fvector2 { x: v.x, y: v.y })?;
    Ok(1)
}

fn font(stack: &mut Stack, f: Option<Rc<Font>>) -> Result<i32, String> {
    match f {
        Some(f) => stack.push_object(FontHandle(f))?,
        None => stack.push(&Value::Nil),
    }
    Ok(1)
}

fn font_at(stack: &Stack, index: i32) -> Option<Rc<Font>> {
    stack.with(index, |h: &FontHandle| h.0.clone()).ok()
}

fn font_by_name(name: &str) -> Option<Rc<Font>> {
    with_ui(|ui| ui.fonts.get(name).cloned()).flatten()
}

fn text_align(a: i32) -> TextAlign {
    match a {
        1 => TextAlign::Right,
        2 => TextAlign::Center,
        _ => TextAlign::Left,
    }
}

fn v_text_align(a: i32) -> VTextAlign {
    match a {
        1 => VTextAlign::Center,
        2 => VTextAlign::Bottom,
        _ => VTextAlign::Top,
    }
}

fn page_of(page: i32) -> PageId {
    match page {
        0 => PageId::Main,
        1 => PageId::NewGame,
        2 => PageId::NewNetworkGame,
        _ => PageId::None,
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

/// A member of a class whose data is `$data`: `$body` is given the stack and
/// the window.
macro_rules! of {
    ($data:ty, |$s:ident, $w:ident| $body:expr_2021) => {
        f!(|$s| {
            let $w = this_of::<$data>($s)?;
            $body
        })
    };
}

// ---- The script windows' hooks ----

impl Core {
    /// Calls a member of the script's own object of a window, by name. Returns
    /// `None` if the script no longer holds it (the window then does what its class
    /// does) or the member failed (which is told).
    fn call_window_member(
        &self,
        window: &dyn Window,
        name: &str,
        arguments: &[Arg],
        wanted: Wanted,
    ) -> Option<Given> {
        let l = self.state();
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let found = unsafe {
            let had = push_own(l, window);
            if had {
                lua_pop(l, 1);
            }
            had
        };
        if !found {
            return None;
        }
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        let push = || unsafe {
            push_own(l, window);
        };
        match self.call_member(&push, name, arguments, wanted) {
            Ok(given) => Some(given),
            Err(error) => {
                self.log(LogLevel::Error, &format!("UI: {name}: {error}"));
                None
            }
        }
    }
}

/// A `CUIScriptWnd` a script made: `OnKeyboard`, `Update` and `Dispatch` are
/// asked of its object.
fn hook_script_wnd(core: &Core, window: &Rc<ScriptWnd>) {
    let core = CorePtr::new(core);
    let weak = Rc::downgrade(window);
    let sw = window.sw();
    let w = weak.clone();
    let c_key = core.clone();
    *sw.on_keyboard.borrow_mut() = Some(Rc::new(move |dik: i32, action: i32| {
        let (Some(window), Some(core)) = (w.upgrade(), c_key.upgrade()) else {
            return false;
        };
        match core.call_window_member(
            &*window,
            "OnKeyboard",
            &[Arg::Number(f64::from(dik)), Arg::Number(f64::from(action))],
            Wanted::Bool,
        ) {
            Some(Given::Bool(taken)) => taken,
            Some(_) => false,
            None => window.on_keyboard_base(dik, action),
        }
    }));
    let w = weak.clone();
    let c_upd = core.clone();
    *sw.on_update.borrow_mut() = Some(Rc::new(move || {
        let (Some(window), Some(core)) = (w.upgrade(), c_upd.upgrade()) else {
            return;
        };
        if core
            .call_window_member(&*window, "Update", &[], Wanted::Nothing)
            .is_none()
        {
            window.update_base();
        }
    }));
    let w = weak;
    let c_disp = core;
    *sw.on_dispatch.borrow_mut() = Some(Rc::new(move |cmd: i32, param: i32| {
        let (Some(window), Some(core)) = (w.upgrade(), c_disp.upgrade()) else {
            return true;
        };
        match core.call_window_member(
            &*window,
            "Dispatch",
            &[Arg::Number(f64::from(cmd)), Arg::Number(f64::from(param))],
            Wanted::Bool,
        ) {
            Some(Given::Bool(taken)) => taken,
            Some(_) => false,
            None => window.dispatch_base(cmd, param),
        }
    }));
}

/// `AddCallback(name, event, function[, object])`: the function (with the
/// object, if one) is called when the named control sends the event.
fn add_callback(s: &mut Stack) -> Result<i32, String> {
    let window = this_of::<ScriptWndData>(s)?;
    let core = CorePtr::new(core(s)?);
    let Value::Str(name) = s.value(2) else {
        return Ok(0);
    };
    let msg = int_at(s, 3);
    let l = s.l;
    // SAFETY: the state that called this function, live while the function runs.
    let (function, object) = unsafe {
        lua_pushvalue(l, 4);
        let function = luaL_ref(l, LUA_REGISTRYINDEX);
        let object = if s.top() >= 5 && !lua_isnil(l, 5) {
            lua_pushvalue(l, 5);
            Some(luaL_ref(l, LUA_REGISTRYINDEX))
        } else {
            None
        };
        (function, object)
    };
    window.add_script_callback(
        &name,
        msg,
        Some(Rc::new(move || {
            let Some(core) = core.upgrade() else { return };
            let l = core.state();
            // SAFETY: the engine's own Lua state, which lives as long as the engine does.
            unsafe {
                let top = lua_gettop(l);
                lua_pushcclosure(l, crate::engine::traceback, 0);
                lua_rawgeti(l, LUA_REGISTRYINDEX, function);
                let arguments = match object {
                    Some(object) => {
                        lua_rawgeti(l, LUA_REGISTRYINDEX, object);
                        1
                    }
                    None => 0,
                };
                if lua_pcall(l, arguments, 0, top + 1) != 0 {
                    let message = Stack { l }.string_lenient(-1);
                    core.log(LogLevel::Error, &format!("UI callback: {message}"));
                }
                lua_settop(l, top);
            }
        })),
    );
    Ok(0)
}

// ---- CScriptXmlInit ----

fn xml_of(stack: &Stack) -> Result<Rc<RefCell<XmlReader>>, String> {
    stack.with(1, |h: &XmlInitHandle| h.xml.clone()).map_err(q)
}

/// Puts a control made from the XML on its parent (for a scroll view, into it).
fn attach(control: Wnd, parent: Option<Wnd>) -> Wnd {
    control.set_auto_delete(true);
    if let Some(parent) = parent {
        if try_data::<ScrollViewData>(&*parent).is_some() {
            parent.add_window(&control, true);
        } else {
            parent.attach_child(&control);
        }
    }
    control
}

/// `CScriptXmlInit::Init<control>(path, parent)`: `make` makes the control
/// named after the path, and `init` reads it.
fn xml_control(
    s: &mut Stack,
    default_name: &str,
    kind: u16,
    make: fn(&str) -> Wnd,
    init: fn(&XmlReader, &str, &dyn Window),
) -> Result<i32, String> {
    let xml = xml_of(s)?;
    let path = match s.value(2) {
        Value::Str(path) => Some(path),
        _ => None,
    };
    let parent = window_at(s, 3).ok();
    let control = make(path.as_deref().unwrap_or(default_name));
    init(&xml.borrow(), path.as_deref().unwrap_or(""), &*control);
    let control = attach(control, parent);
    push_window(s, Some(control), kind)
}

// ---- The main menu and the keys ----

/// Returns `GetTextureInfo`'s texture description: the id's, or else the
/// default's.
fn texture_info(core: &Core, name: &str) -> Option<(String, Rect)> {
    core.ui_context()
        .borrow()
        .textures
        .find(name)
        .map(|info| (info.file.clone(), info.rect))
}

/// Registers the UI's classes and functions (`ExportUi`).
pub fn register_ui(lua: &mut Lua) -> Result<(), String> {
    lua.class::<FontClass>("CGameFont")
        .constant("alLeft", 0.0)
        .constant("alRight", 1.0)
        .constant("alCenter", 2.0)
        .register()?;
    lua.class::<FontHandle>("CGameFont_object").register()?;
    lua.class::<TexInfo>("TEX_INFO")
        .function(
            "get_file_name",
            f!(|s| {
                let file = s.with(1, |t: &TexInfo| t.file.clone()).map_err(q)?;
                text(s, file)
            }),
        )
        .function(
            "get_rect",
            f!(|s| {
                let r = s.with(1, |t: &TexInfo| t.rect).map_err(q)?;
                s.push_object(r)?;
                Ok(1)
            }),
        )
        .register()?;
    // `CUITextureMaster::FindItem`: the id's entry, or else the default's (X-Ray
    // asserts when neither is there).
    lua.register(
        "GetTextureInfo",
        f!(|s| {
            let core = core(s)?;
            let (name, fallback) = (text_of(s, 1), text_of(s, 2));
            let info = match texture_info(core, &name).or_else(|| texture_info(core, &fallback)) {
                Some((file, r)) => TexInfo {
                    file,
                    rect: Frect {
                        x1: r.x1,
                        y1: r.y1,
                        x2: r.x2,
                        y2: r.y2,
                    },
                },
                None => {
                    core.log(
                        LogLevel::Warning,
                        &format!("GetTextureInfo: no texture description {name} or {fallback}"),
                    );
                    TexInfo {
                        file: name,
                        rect: Frect::default(),
                    }
                }
            };
            s.push_object(info)?;
            Ok(1)
        }),
    );
    lua.register(
        "GetTextureName",
        f!(|s| {
            let core = core(s)?;
            let name = text_of(s, 1);
            let file = texture_info(core, &name).map_or(name, |(file, _)| file);
            text(s, file)
        }),
    );
    lua.register(
        "GetTextureRect",
        f!(|s| {
            let core = core(s)?;
            let r = texture_info(core, &text_of(s, 1)).map_or(Rect::default(), |(_, r)| r);
            frect(s, r)
        }),
    );
    lua.register("GetFontSmall", f!(|s| font(s, font_by_name("small"))));
    lua.register("GetFontMedium", f!(|s| font(s, font_by_name("medium"))));
    lua.register("GetFontDI", f!(|s| font(s, font_by_name("di"))));
    lua.register(
        "GetFontGraffiti19Russian",
        f!(|s| font(s, font_by_name("graffiti19"))),
    );
    lua.register(
        "GetFontGraffiti22Russian",
        f!(|s| font(s, font_by_name("graffiti22"))),
    );
    lua.register(
        "GetFontLetterica16Russian",
        f!(|s| font(s, font_by_name("letterica16"))),
    );
    lua.register(
        "GetFontLetterica18Russian",
        f!(|s| font(s, font_by_name("letterica18"))),
    );
    lua.register(
        "GetFontGraffiti32Russian",
        f!(|s| font(s, font_by_name("graffiti32"))),
    );
    lua.register(
        "GetFontGraffiti50Russian",
        f!(|s| font(s, font_by_name("graffiti50"))),
    );
    lua.register(
        "GetFontLetterica25",
        f!(|s| font(s, font_by_name("letterica25"))),
    );
    lua.register(
        "GetARGB",
        f!(|s| {
            let c = color_argb(
                color_at(s, 1) & 0xFF,
                color_at(s, 2) & 0xFF,
                color_at(s, 3) & 0xFF,
                color_at(s, 4) & 0xFF,
            );
            number(s, f64::from(c))
        }),
    );
    lua.register(
        "GetCursorPosition",
        f!(|s| {
            let c = with_ui(|ui| ui.cursor).unwrap_or_default();
            vector2(s, c)
        }),
    );
    lua.register(
        "SetCursorPosition",
        f!(|s| {
            let p = s.get::<Fvector2>(1).map_err(q)?;
            with_ui(|ui| ui.cursor = Vec2::new(p.x, p.y));
            Ok(0)
        }),
    );

    register_windows(lua)?;
    register_holders(lua)?;
    register_xml_init(lua)?;
    register_menu(lua)?;
    Ok(())
}

fn register_windows(lua: &mut Lua) -> Result<(), String> {
    lua.class::<WndHandle>("noolith_window").register()?;
    // `CUIWindow`.
    lua.class::<Ui<{ class::WINDOW }>>("CUIWindow")
        .constructor(|s| {
            let window: Wnd = PlainWindow::new("CUIWindow");
            remember(s, &*window);
            Ok(Ui(WndHandle(window)))
        })
        .function(
            "AttachChild",
            f!(|s| {
                let w = this(s)?;
                if let Some(child) = adopt(s, 2) {
                    w.attach_child(&child);
                }
                Ok(0)
            }),
        )
        .function(
            "DetachChild",
            f!(|s| {
                let w = this(s)?;
                if let Ok(child) = window_at(s, 2) {
                    w.detach_child(&*child);
                }
                if let Ok(core) = core(s) {
                    core.release_orphans();
                }
                Ok(0)
            }),
        )
        .function(
            "SetAutoDelete",
            f!(|s| {
                this(s)?.set_auto_delete(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "IsAutoDelete",
            f!(|s| {
                let v = this(s)?.is_auto_delete();
                boolean(s, v)
            }),
        )
        .function(
            "IsCursorOverWindow",
            f!(|s| {
                let v = this(s)?.cursor_over_window();
                boolean(s, v)
            }),
        )
        .function(
            "GetAbsoluteRect",
            f!(|s| {
                let r = this(s)?.get_absolute_rect();
                frect(s, r)
            }),
        )
        .function(
            "Init",
            f!(|s| {
                let w = this(s)?;
                if let Ok(r) = rect_at(s, 2) {
                    w.set_wnd_rect(r);
                } else {
                    let (x, y) = (number_at(s, 2), number_at(s, 3));
                    w.set_wnd_rect(Rect::new(x, y, x + number_at(s, 4), y + number_at(s, 5)));
                }
                Ok(0)
            }),
        )
        .function(
            "GetWndRect",
            f!(|s| {
                let r = this(s)?.get_wnd_rect();
                frect(s, r)
            }),
        )
        .function(
            "SetWndRect",
            f!(|s| {
                let w = this(s)?;
                if let Ok(r) = rect_at(s, 2) {
                    w.set_wnd_rect(r);
                } else {
                    let (x, y) = (number_at(s, 2), number_at(s, 3));
                    w.set_wnd_rect(Rect::new(x, y, x + number_at(s, 4), y + number_at(s, 5)));
                }
                Ok(0)
            }),
        )
        .function(
            "GetWndPos",
            f!(|s| {
                let p = this(s)?.get_wnd_pos();
                vector2(s, p)
            }),
        )
        .function(
            "SetWndPos",
            f!(|s| {
                let w = this(s)?;
                match s.get::<Fvector2>(2) {
                    Ok(p) => w.set_wnd_pos(Vec2::new(p.x, p.y)),
                    Err(_) => w.set_wnd_pos(Vec2::new(number_at(s, 2), number_at(s, 3))),
                }
                Ok(0)
            }),
        )
        .function(
            "GetWndSize",
            f!(|s| {
                let p = this(s)?.get_wnd_size();
                vector2(s, p)
            }),
        )
        .function(
            "SetWndSize",
            f!(|s| {
                let w = this(s)?;
                match s.get::<Fvector2>(2) {
                    Ok(p) => w.set_wnd_size(Vec2::new(p.x, p.y)),
                    Err(_) => w.set_wnd_size(Vec2::new(number_at(s, 2), number_at(s, 3))),
                }
                Ok(0)
            }),
        )
        .function(
            "GetWidth",
            f!(|s| {
                let v = this(s)?.get_width();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetWidth",
            f!(|s| {
                this(s)?.set_width(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetHeight",
            f!(|s| {
                let v = this(s)?.get_height();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetHeight",
            f!(|s| {
                this(s)?.set_height(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "Enable",
            f!(|s| {
                this(s)?.enable(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "IsEnabled",
            f!(|s| {
                let v = this(s)?.is_enabled();
                boolean(s, v)
            }),
        )
        .function(
            "Show",
            f!(|s| {
                this(s)?.show(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "IsShown",
            f!(|s| {
                let v = this(s)?.is_shown();
                boolean(s, v)
            }),
        )
        .function(
            "SetFont",
            f!(|s| {
                let w = this(s)?;
                if try_data::<StaticData>(&*w).is_some() {
                    w.set_font(font_at(s, 2));
                }
                Ok(0)
            }),
        )
        .function(
            "GetFont",
            f!(|s| {
                let w = this(s)?;
                let f = if try_data::<StaticData>(&*w).is_some() {
                    w.get_font()
                } else {
                    None
                };
                font(s, f)
            }),
        )
        .function(
            "GetMouseX",
            f!(|s| {
                let v = this(s)?.get_cursor_pos().x;
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetMouseY",
            f!(|s| {
                let v = this(s)?.get_cursor_pos().y;
                number(s, f64::from(v))
            }),
        )
        .function(
            "WindowName",
            f!(|s| {
                let v = this(s)?.window_name();
                text(s, v)
            }),
        )
        .function(
            "SetWindowName",
            f!(|s| {
                this(s)?.set_window_name(&text_of(s, 2));
                nothing()
            }),
        )
        .register()?;

    // `CUILines`.
    lua.class::<LinesHandle>("CUILines")
        .function(
            "SetFont",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let f = font_at(s, 2);
                with_text_of(&*w, |t| t.set_font(f));
                nothing()
            }),
        )
        .function(
            "SetText",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let v = text_of(s, 2);
                with_text_of(&*w, |t| t.set_text(&v));
                nothing()
            }),
        )
        .function(
            "SetTextST",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let id = text_of(s, 2);
                let v = with_ui(|ui| ui.strings.translate(&id)).unwrap_or(id);
                with_text_of(&*w, |t| t.set_text(&v));
                nothing()
            }),
        )
        .function(
            "GetText",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let v = with_text_of(&*w, |t| t.get_text().to_string());
                text(s, v)
            }),
        )
        .function(
            "SetElipsis",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let b = s.boolean(2);
                with_text_of(&*w, |t| t.set_ellipsis(b));
                nothing()
            }),
        )
        .function(
            "SetEllipsis",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let b = s.boolean(2);
                with_text_of(&*w, |t| t.set_ellipsis(b));
                nothing()
            }),
        )
        .function(
            "SetTextColor",
            f!(|s| {
                let w = s.with(1, |h: &LinesHandle| h.0.clone()).map_err(q)?;
                let c = text_color_at(s, 2);
                with_text_of(&*w, |t| t.set_text_color(c));
                nothing()
            }),
        )
        .register()?;

    // `CUIStatic`.
    lua.class::<Ui<{ class::STATIC }>>("CUIStatic")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(Static::new("CUIStatic")))))
        .function(
            "TextControl",
            of!(StaticData, |s, w| {
                s.push_object(LinesHandle(w))?;
                Ok(1)
            }),
        )
        .function(
            "SetText",
            of!(StaticData, |s, w| {
                w.set_text(&text_of(s, 2));
                nothing()
            }),
        )
        .function(
            "SetTextST",
            of!(StaticData, |s, w| {
                w.set_text_st(&text_of(s, 2));
                nothing()
            }),
        )
        .function(
            "GetText",
            of!(StaticData, |s, w| {
                let v = w.get_text();
                text(s, v)
            }),
        )
        .function(
            "SetTextOffset",
            of!(StaticData, |s, w| {
                w.set_text_offset(number_at(s, 2), number_at(s, 3));
                nothing()
            }),
        )
        .function(
            "SetTextX",
            of!(StaticData, |s, w| {
                let y = with_text_of(&*w, |t| t.get_text_offset().y);
                w.set_text_offset(number_at(s, 2), y);
                nothing()
            }),
        )
        .function(
            "SetTextY",
            of!(StaticData, |s, w| {
                let x = with_text_of(&*w, |t| t.get_text_offset().x);
                w.set_text_offset(x, number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetTextX",
            of!(StaticData, |s, w| {
                let v = with_text_of(&*w, |t| t.get_text_offset().x);
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetTextY",
            of!(StaticData, |s, w| {
                let v = with_text_of(&*w, |t| t.get_text_offset().y);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetColor",
            of!(StaticData, |s, w| {
                w.set_texture_color(color_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetColor",
            of!(StaticData, |s, w| {
                let v = w.get_texture_color();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetFont",
            of!(StaticData, |s, w| {
                w.set_font(font_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetFont",
            of!(StaticData, |s, w| {
                let v = w.get_font();
                font(s, v)
            }),
        )
        .function(
            "SetTextColor",
            of!(StaticData, |s, w| {
                w.set_text_color(text_color_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetTextColor",
            of!(StaticData, |s, w| {
                let v = w.get_text_color();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetTextComplexMode",
            of!(StaticData, |s, w| {
                w.set_text_complex_mode(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "SetTextAlignment",
            of!(StaticData, |s, w| {
                w.set_text_alignment(text_align(int_at(s, 2)));
                nothing()
            }),
        )
        .function(
            "SetTextAlign",
            of!(StaticData, |s, w| {
                w.set_text_alignment(text_align(int_at(s, 2)));
                nothing()
            }),
        )
        .function(
            "SetVTextAlignment",
            of!(StaticData, |s, w| {
                w.set_v_text_alignment(v_text_align(int_at(s, 2)));
                nothing()
            }),
        )
        .function(
            "AdjustHeightToText",
            of!(StaticData, |_s, w| {
                w.adjust_height_to_text();
                nothing()
            }),
        )
        .function(
            "AdjustWidthToText",
            of!(StaticData, |_s, w| {
                w.adjust_width_to_text();
                nothing()
            }),
        )
        .function(
            "InitTexture",
            of!(StaticData, |s, w| {
                w.init_texture(&text_of(s, 2));
                nothing()
            }),
        )
        .function(
            "InitTextureEx",
            of!(StaticData, |s, w| {
                let shader = match s.value(3) {
                    Value::Str(shader) => shader,
                    _ => "hud\\default".to_string(),
                };
                w.init_texture_ex(&text_of(s, 2), &shader);
                nothing()
            }),
        )
        .function(
            "SetTextureColor",
            of!(StaticData, |s, w| {
                w.set_texture_color(color_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetTextureColor",
            of!(StaticData, |s, w| {
                let v = w.get_texture_color();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetTextureOffset",
            of!(StaticData, |s, w| {
                w.set_texture_offset(number_at(s, 2), number_at(s, 3));
                nothing()
            }),
        )
        .function(
            "SetTextureRect",
            of!(StaticData, |s, w| {
                w.set_texture_rect(rect_at(s, 2)?);
                nothing()
            }),
        )
        .function(
            "GetTextureRect",
            of!(StaticData, |s, w| {
                let r = w.get_texture_rect();
                frect(s, r)
            }),
        )
        .function(
            "SetOriginalRect",
            of!(StaticData, |s, w| {
                w.set_texture_rect(rect_at(s, 2)?);
                nothing()
            }),
        )
        .function(
            "GetOriginalRect",
            of!(StaticData, |s, w| {
                let r = w.get_texture_rect();
                frect(s, r)
            }),
        )
        .function(
            "SetStretchTexture",
            of!(StaticData, |s, w| {
                w.set_stretch_texture(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "GetStretchTexture",
            of!(StaticData, |s, w| {
                let v = w.get_stretch_texture();
                boolean(s, v)
            }),
        )
        .function(
            "SetHeading",
            of!(StaticData, |s, w| {
                w.set_heading(number_at(s, 2));
                nothing()
            }),
        )
        .function("GetHeading", of!(StaticData, |s, _w| number(s, 0.0)))
        .function(
            "SetEllipsis",
            of!(StaticData, |s, w| {
                w.set_ellipsis(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "SetElipsis",
            of!(StaticData, |s, w| {
                w.set_ellipsis(s.boolean(2));
                nothing()
            }),
        )
        .function("ClipperOn", of!(StaticData, |_s, _w| nothing()))
        .function("ClipperOff", of!(StaticData, |_s, _w| nothing()))
        .register()?;

    lua.class::<Ui<{ class::BUTTON }>>("CUIButton")
        .base::<Ui<{ class::STATIC }>>()
        .constructor(|_| Ok(Ui(WndHandle(Button::new("CUIButton")))))
        .register()?;
    lua.class::<Ui<{ class::BUTTON_3T }>>("CUI3tButton")
        .base::<Ui<{ class::BUTTON }>>()
        .constructor(|_| Ok(Ui(WndHandle(Button3t::new("CUI3tButton")))))
        .function(
            "InitTexture",
            of!(Button3tData, |s, w| {
                w.init_3t_texture(&text_of(s, 2));
                nothing()
            }),
        )
        .register()?;
    lua.class::<Ui<{ class::CHECK_BUTTON }>>("CUICheckButton")
        .base::<Ui<{ class::BUTTON_3T }>>()
        .constructor(|_| Ok(Ui(WndHandle(CheckButton::new("CUICheckButton")))))
        .function(
            "GetCheck",
            of!(CheckButtonData, |s, w| {
                let v = w.get_check();
                boolean(s, v)
            }),
        )
        .function(
            "SetCheck",
            of!(CheckButtonData, |s, w| {
                w.set_check(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "SetDependControl",
            of!(CheckButtonData, |s, w| {
                let other = window_at(s, 2).ok();
                w.set_depend_control(other.as_deref());
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::TAB_CONTROL }>>("CUITabControl")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(TabControl::new("CUITabControl")))))
        .function(
            "AddItem",
            of!(TabControlData, |s, w| {
                if let Some(button) =
                    adopt(s, 2).filter(|b| try_data::<Button3tData>(&**b).is_some())
                {
                    w.add_tab(&button, &button.window_name());
                }
                nothing()
            }),
        )
        .function(
            "GetActiveId",
            of!(TabControlData, |s, w| {
                let v = w.get_active_id();
                text(s, v)
            }),
        )
        .function(
            "GetActiveIndex",
            of!(TabControlData, |s, w| {
                let v = w.get_active_index();
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetTabsCount",
            of!(TabControlData, |s, w| {
                let v = w.get_tabs_count();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetActiveTab",
            of!(TabControlData, |s, w| {
                w.set_active_tab(&text_of(s, 2));
                nothing()
            }),
        )
        .function(
            "SetNewActiveTab",
            of!(TabControlData, |s, w| {
                w.set_active_tab_by_index(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetButtonById",
            of!(TabControlData, |s, w| {
                let b = w.get_button_by_id(&text_of(s, 2));
                push_window(s, b, class::BUTTON_3T)
            }),
        )
        .function(
            "GetButtonByIndex",
            of!(TabControlData, |s, w| {
                let index = int_at(s, 2);
                let b = w
                    .children()
                    .into_iter()
                    .filter(|c| try_data::<Button3tData>(&**c).is_some())
                    .nth(usize::try_from(index).unwrap_or(usize::MAX));
                push_window(s, b, class::BUTTON_3T)
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::SCROLL_VIEW }>>("CUIScrollView")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(ScrollView::new("CUIScrollView")))))
        .function(
            "AddWindow",
            of!(ScrollViewData, |s, w| {
                let auto_delete = s.boolean(3);
                if let Some(child) = adopt(s, 2) {
                    w.add_window(&child, auto_delete);
                }
                nothing()
            }),
        )
        .function(
            "RemoveWindow",
            of!(ScrollViewData, |s, w| {
                if let Ok(child) = window_at(s, 2) {
                    w.remove_window(&*child);
                }
                nothing()
            }),
        )
        .function(
            "Clear",
            of!(ScrollViewData, |_s, w| {
                w.clear_view();
                nothing()
            }),
        )
        .function(
            "ScrollToBegin",
            of!(ScrollViewData, |_s, w| {
                w.scroll_to_begin();
                nothing()
            }),
        )
        .function(
            "ScrollToEnd",
            of!(ScrollViewData, |_s, w| {
                w.scroll_to_end();
                nothing()
            }),
        )
        .function(
            "GetMinScrollPos",
            of!(ScrollViewData, |s, _w| number(s, 0.0)),
        )
        .function(
            "GetMaxScrollPos",
            of!(ScrollViewData, |s, w| {
                let v = w.get_pad_size().y as i32;
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetCurrentScrollPos",
            of!(ScrollViewData, |s, w| {
                let v = w.get_current_scroll_pos();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetFixedScrollBar",
            of!(ScrollViewData, |s, w| {
                w.sv().fixed_scroll_bar.set(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "SetScrollPos",
            of!(ScrollViewData, |s, w| {
                w.set_current_scroll_pos(int_at(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::LIST_BOX_ITEM }>>("CUIListBoxItem")
        .base::<Ui<{ class::BUTTON_3T }>>()
        .constructor(|s| {
            let window: Wnd = ListBoxItem::new(number_at(s, 2));
            remember(s, &*window);
            Ok(Ui(WndHandle(window)))
        })
        .function(
            "GetTextItem",
            of!(ListBoxItemData, |s, w| {
                let t = w.get_text_item();
                push_window(s, Some(t), class::STATIC)
            }),
        )
        .function(
            "AddTextField",
            of!(ListBoxItemData, |s, w| {
                let t = w.add_text_field(&text_of(s, 2), number_at(s, 3));
                push_window(s, Some(t), class::STATIC)
            }),
        )
        .function(
            "SetTextColor",
            of!(ListBoxItemData, |s, w| {
                w.set_item_text_color(text_color_at(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::LIST_ITEM }>>("CUIListItem")
        .base::<Ui<{ class::BUTTON }>>()
        .constructor(|s| {
            let window: Wnd = ListBoxItem::new(22.0);
            remember(s, &*window);
            Ok(Ui(WndHandle(window)))
        })
        .function(
            "SetTextColor",
            of!(ListBoxItemData, |s, w| {
                w.set_item_text_color(text_color_at(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::LIST_ITEM_EX }>>("CUIListItemEx")
        .base::<Ui<{ class::LIST_ITEM }>>()
        .constructor(|s| {
            let window: Wnd = ListBoxItem::new(22.0);
            remember(s, &*window);
            Ok(Ui(WndHandle(window)))
        })
        .function("SetSelectionColor", f!(|_s| nothing()))
        .register()?;

    lua.class::<Ui<{ class::LIST_WND }>>("CUIListWnd")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(ListBox::new("CUIListWnd")))))
        .function(
            "AddItem",
            of!(ListBoxData, |s, w| {
                if let Some(item) =
                    adopt(s, 2).filter(|i| try_data::<ListBoxItemData>(&**i).is_some())
                {
                    if item.get_height() <= 0.0 {
                        item.set_height(w.lb().item_height.get().max(18.0));
                    }
                    w.add_existing_item(&item);
                }
                boolean(s, true)
            }),
        )
        .function(
            "RemoveItem",
            of!(ListBoxData, |s, w| {
                if let Ok(item) = window_at(s, 2) {
                    w.remove_item(&*item);
                } else if let Some(item) = w.get_item_by_index(int_at(s, 2)) {
                    w.remove_item(&*item);
                }
                if let Ok(core) = core(s) {
                    core.release_orphans();
                }
                nothing()
            }),
        )
        .function(
            "RemoveAll",
            of!(ListBoxData, |s, w| {
                w.remove_all();
                if let Ok(core) = core(s) {
                    core.release_orphans();
                }
                nothing()
            }),
        )
        .function(
            "GetSize",
            of!(ListBoxData, |s, w| number(s, w.get_size() as f64)),
        )
        .function(
            "GetSelectedItem",
            of!(ListBoxData, |s, w| number(
                s,
                f64::from(w.get_selected_index())
            )),
        )
        .function(
            "GetFocusedItem",
            of!(ListBoxData, |s, w| number(
                s,
                f64::from(w.get_selected_index())
            )),
        )
        .function(
            "SetFocusedItem",
            of!(ListBoxData, |s, w| {
                w.set_selected_index(int_at(s, 2));
                nothing()
            }),
        )
        .function("ResetFocusCapture", of!(ListBoxData, |_s, _w| nothing()))
        .function(
            "GetItem",
            of!(ListBoxData, |s, w| {
                let i = w.get_item_by_index(int_at(s, 2));
                push_window(s, i, class::LIST_ITEM)
            }),
        )
        .function(
            "GetItemPos",
            of!(ListBoxData, |s, w| {
                let pos = match window_at(s, 2) {
                    Ok(want) => (0..w.get_size())
                        .find(|&idx| {
                            w.get_item_by_index(idx as i32)
                                .is_some_and(|it| it.is(&*want))
                        })
                        .map_or(-1, |idx| idx as i32),
                    Err(_) => -1,
                };
                number(s, f64::from(pos))
            }),
        )
        .function(
            "ShowSelectedItem",
            of!(ListBoxData, |s, w| {
                let show = if s.top() >= 2 { s.boolean(2) } else { true };
                w.show_selected_item(show);
                nothing()
            }),
        )
        .function(
            "ScrollToBegin",
            of!(ListBoxData, |_s, w| {
                w.scroll_to_begin();
                nothing()
            }),
        )
        .function(
            "ScrollToEnd",
            of!(ListBoxData, |_s, w| {
                w.scroll_to_end();
                nothing()
            }),
        )
        .function(
            "ScrollToPos",
            of!(ListBoxData, |s, w| {
                w.set_current_scroll_pos(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetItemHeight",
            of!(ListBoxData, |s, w| {
                w.lb().item_height.set(number_at(s, 2));
                nothing()
            }),
        )
        .function("EnableScrollBar", of!(ListBoxData, |_s, _w| nothing()))
        .function(
            "IsScrollBarEnabled",
            of!(ListBoxData, |s, _w| boolean(s, true)),
        )
        .register()?;

    lua.class::<Ui<{ class::LIST_BOX }>>("CUIListBox")
        .base::<Ui<{ class::SCROLL_VIEW }>>()
        .constructor(|_| Ok(Ui(WndHandle(ListBox::new("CUIListBox")))))
        .function(
            "ShowSelectedItem",
            of!(ListBoxData, |s, w| {
                w.show_selected_item(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "RemoveAll",
            of!(ListBoxData, |s, w| {
                w.remove_all();
                if let Ok(core) = core(s) {
                    core.release_orphans();
                }
                nothing()
            }),
        )
        .function(
            "GetSize",
            of!(ListBoxData, |s, w| {
                let v = w.get_size();
                number(s, v as f64)
            }),
        )
        .function(
            "GetSelectedItem",
            of!(ListBoxData, |s, w| {
                let i = w.get_selected_item();
                push_window(s, i, class::LIST_BOX_ITEM)
            }),
        )
        .function(
            "GetSelectedIndex",
            of!(ListBoxData, |s, w| {
                let v = w.get_selected_index();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetSelectedIndex",
            of!(ListBoxData, |s, w| {
                w.set_selected_index(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetItemHeight",
            of!(ListBoxData, |s, w| {
                w.lb().item_height.set(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetItemHeight",
            of!(ListBoxData, |s, w| {
                let v = w.lb().item_height.get();
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetItemByIndex",
            of!(ListBoxData, |s, w| {
                let i = w.get_item_by_index(int_at(s, 2));
                push_window(s, i, class::LIST_BOX_ITEM)
            }),
        )
        .function(
            "GetItem",
            of!(ListBoxData, |s, w| {
                let i = w.get_item_by_index(int_at(s, 2));
                push_window(s, i, class::WINDOW)
            }),
        )
        .function(
            "RemoveItem",
            of!(ListBoxData, |s, w| {
                if let Ok(item) = window_at(s, 2) {
                    w.remove_item(&*item);
                }
                if let Ok(core) = core(s) {
                    core.release_orphans();
                }
                nothing()
            }),
        )
        .function(
            "AddTextItem",
            of!(ListBoxData, |s, w| {
                let i = w.add_text_item(&text_of(s, 2));
                push_window(s, Some(i), class::LIST_BOX_ITEM)
            }),
        )
        .function(
            "AddExistingItem",
            of!(ListBoxData, |s, w| {
                if let Some(item) =
                    adopt(s, 2).filter(|i| try_data::<ListBoxItemData>(&**i).is_some())
                {
                    w.add_existing_item(&item);
                }
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::FRAME_WINDOW }>>("CUIFrameWindow")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(FrameWindow::new("CUIFrameWindow")))))
        .function(
            "SetWidth",
            of!(FrameWindowData, |s, w| {
                w.set_width(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetHeight",
            of!(FrameWindowData, |s, w| {
                w.set_height(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetColor",
            of!(FrameWindowData, |s, w| {
                w.set_frame_color(color_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetTitleStatic",
            of!(FrameWindowData, |s, w| {
                let t = w
                    .find_child("title")
                    .filter(|t| try_data::<StaticData>(&**t).is_some());
                push_window(s, t, class::STATIC)
            }),
        )
        .function(
            "Init",
            of!(FrameWindowData, |s, w| {
                let (x, y) = (number_at(s, 3), number_at(s, 4));
                w.set_wnd_rect(Rect::new(x, y, x + number_at(s, 5), y + number_at(s, 6)));
                w.init_frame_texture(&text_of(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::FRAME_LINE }>>("CUIFrameLineWnd")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(FrameLine::new("CUIFrameLineWnd")))))
        .function(
            "SetWidth",
            of!(FrameLineData, |s, w| {
                w.set_width(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetHeight",
            of!(FrameLineData, |s, w| {
                w.set_height(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetColor",
            of!(FrameLineData, |s, w| {
                w.set_line_color(color_at(s, 2));
                nothing()
            }),
        )
        .function(
            "SetOrientation",
            of!(FrameLineData, |s, w| {
                w.set_line_vertical(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "GetTitleStatic",
            of!(FrameLineData, |s, w| {
                let t = w.title();
                push_window(s, Some(t), class::STATIC)
            }),
        )
        .function(
            "Init",
            of!(FrameLineData, |s, w| {
                let (x, y) = (number_at(s, 3), number_at(s, 4));
                w.set_wnd_rect(Rect::new(x, y, x + number_at(s, 5), y + number_at(s, 6)));
                w.set_line_vertical(!s.boolean(7));
                w.init_line_texture(&text_of(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::EDIT_BOX }>>("CUIEditBox")
        .base::<Ui<{ class::FRAME_LINE }>>()
        .constructor(|_| Ok(Ui(WndHandle(EditBox::new("CUIEditBox")))))
        .function(
            "SetText",
            of!(EditBoxData, |s, w| {
                w.set_edit_text(&text_of(s, 2));
                nothing()
            }),
        )
        .function(
            "GetText",
            of!(EditBoxData, |s, w| {
                let v = w.get_edit_text();
                text(s, v)
            }),
        )
        .function(
            "CaptureFocus",
            of!(EditBoxData, |s, w| {
                w.capture_focus(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "InitTexture",
            of!(EditBoxData, |s, w| {
                w.init_line_texture(&text_of(s, 2));
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::COMBO_BOX }>>("CUIComboBox")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(ComboBox::new("CUIComboBox")))))
        .function("SetVertScroll", of!(ComboBoxData, |_s, _w| nothing()))
        .function(
            "SetListLength",
            of!(ComboBoxData, |s, w| {
                w.cb().list_length.set(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "CurrentID",
            of!(ComboBoxData, |s, w| {
                let v = w.current_id();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetCurrentID",
            of!(ComboBoxData, |s, w| {
                w.set_item_token(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "disable_id",
            of!(ComboBoxData, |s, w| {
                w.disable_id(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "enable_id",
            of!(ComboBoxData, |s, w| {
                w.enable_id(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "AddItem",
            of!(ComboBoxData, |s, w| {
                let i = w.add_combo_item(&text_of(s, 2), int_at(s, 3));
                push_window(s, Some(i), class::LIST_BOX_ITEM)
            }),
        )
        .function(
            "GetText",
            of!(ComboBoxData, |s, w| {
                let v = w.get_combo_text();
                text(s, v)
            }),
        )
        .function(
            "GetTextOf",
            of!(ComboBoxData, |s, _w| text(s, String::new())),
        )
        .function("SetText", of!(ComboBoxData, |_s, _w| nothing()))
        .function(
            "ClearList",
            of!(ComboBoxData, |_s, w| {
                w.clear_list();
                nothing()
            }),
        )
        .function(
            "SetCurrentValue",
            of!(ComboBoxData, |_s, w| {
                w.set_current_opt_value();
                nothing()
            }),
        )
        .function(
            "SetCurrentOptValue",
            of!(ComboBoxData, |_s, w| {
                w.set_current_opt_value();
                nothing()
            }),
        )
        .function(
            "SetCurrentIdx",
            of!(ComboBoxData, |s, w| {
                w.set_item_idx(int_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetCurrentIdx",
            of!(ComboBoxData, |s, w| {
                let v = w.current_id();
                number(s, f64::from(v))
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::TRACK_BAR }>>("CUITrackBar")
        .base::<Ui<{ class::FRAME_LINE }>>()
        .constructor(|_| Ok(Ui(WndHandle(TrackBar::new("CUITrackBar")))))
        .function(
            "GetCheck",
            of!(TrackBarData, |s, w| {
                let v = w.get_i_value() != 0;
                boolean(s, v)
            }),
        )
        .function(
            "SetCheck",
            of!(TrackBarData, |s, w| {
                w.set_i_value(i32::from(s.boolean(2)));
                nothing()
            }),
        )
        .function(
            "GetIValue",
            of!(TrackBarData, |s, w| {
                let v = w.get_i_value();
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetFValue",
            of!(TrackBarData, |s, w| {
                let v = w.get_f_value();
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetOptIBounds",
            of!(TrackBarData, |s, w| {
                w.set_opt_i_bounds(int_at(s, 2), int_at(s, 3));
                nothing()
            }),
        )
        .function(
            "SetOptFBounds",
            of!(TrackBarData, |s, w| {
                w.set_opt_f_bounds(number_at(s, 2), number_at(s, 3));
                nothing()
            }),
        )
        .function(
            "SetCurrentValue",
            of!(TrackBarData, |_s, w| {
                w.set_current_opt_value();
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::PROGRESS_BAR }>>("CUIProgressBar")
        .base::<Ui<{ class::WINDOW }>>()
        .constructor(|_| Ok(Ui(WndHandle(ProgressBar::new("CUIProgressBar")))))
        .function(
            "SetProgressPos",
            of!(ProgressBarData, |s, w| {
                w.set_progress_pos(number_at(s, 2));
                nothing()
            }),
        )
        .function(
            "GetProgressPos",
            of!(ProgressBarData, |s, w| {
                let v = w.get_progress_pos();
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetRange_min",
            of!(ProgressBarData, |s, w| {
                let v = w.get_progress_range().0;
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetRange_max",
            of!(ProgressBarData, |s, w| {
                let v = w.get_progress_range().1;
                number(s, f64::from(v))
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::DIALOG_WND }>>("CUIDialogWnd")
        .base::<Ui<{ class::WINDOW }>>()
        .function(
            "ShowDialog",
            of!(DialogWndData, |s, w| {
                let current = current_dialog_holder();
                if current.is_none()
                    && let Some(core) = s.core()
                    && core.is_game_ui_active()
                    && !core.is_main_menu_active()
                {
                    set_current_dialog_holder(Some(&core.game_ui().holder));
                }
                w.show_dialog(s.boolean(2));
                set_current_dialog_holder(current.as_ref());
                nothing()
            }),
        )
        .function(
            "HideDialog",
            of!(DialogWndData, |s, w| {
                let current = current_dialog_holder();
                if current.is_none()
                    && let Some(core) = s.core()
                    && core.is_game_ui_active()
                    && !core.is_main_menu_active()
                {
                    set_current_dialog_holder(Some(&core.game_ui().holder));
                }
                w.hide_dialog();
                set_current_dialog_holder(current.as_ref());
                nothing()
            }),
        )
        .function(
            "GetHolder",
            of!(DialogWndData, |s, w| {
                match w.get_holder() {
                    Some(holder) => s.push_object(HolderHandle(holder))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "SetHolder",
            of!(DialogWndData, |s, w| {
                let holder = s.with(2, |h: &HolderHandle| h.0.clone()).ok();
                w.set_holder(holder.as_ref());
                nothing()
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::MESSAGE_BOX_EX }>>("CUIMessageBoxEx")
        .base::<Ui<{ class::DIALOG_WND }>>()
        .constructor(|_| Ok(Ui(WndHandle(MessageBoxEx::new()))))
        .function(
            "Init",
            of!(MessageBoxExData, |s, w| {
                message_box(&w, |m| m.init_message_box(&text_of(s, 2)));
                nothing()
            }),
        )
        .function(
            "InitMessageBox",
            of!(MessageBoxExData, |s, w| {
                message_box(&w, |m| m.init_message_box(&text_of(s, 2)));
                nothing()
            }),
        )
        .function(
            "SetText",
            of!(MessageBoxExData, |s, w| {
                message_box(&w, |m| m.set_text(&text_of(s, 2)));
                nothing()
            }),
        )
        .function(
            "GetHost",
            of!(MessageBoxExData, |s, w| {
                let v = message_box(&w, |m| m.get_host()).unwrap_or_default();
                text(s, v)
            }),
        )
        .function(
            "GetPassword",
            of!(MessageBoxExData, |s, w| {
                let v = message_box(&w, |m| m.get_password()).unwrap_or_default();
                text(s, v)
            }),
        )
        .register()?;

    lua.class::<Ui<{ class::SCRIPT_WND }>>("CUIScriptWnd")
        .base::<Ui<{ class::DIALOG_WND }>>()
        .constructor(|s| {
            let window = ScriptWnd::new();
            remember(s, &*window);
            if let Ok(core) = core(s) {
                hook_script_wnd(core, &window);
            }
            Ok(Ui(WndHandle(window)))
        })
        .function("AddCallback", f!(add_callback))
        .function(
            "Register",
            of!(ScriptWndData, |s, w| {
                if let Ok(control) = window_at(s, 2) {
                    match s.value(3) {
                        Value::Str(name) => w.register_named(&*control, &name),
                        _ => w.register(&*control),
                    }
                }
                nothing()
            }),
        )
        .function(
            "Load",
            of!(ScriptWndData, |s, w| {
                let v = w.load_script_wnd(&text_of(s, 2));
                boolean(s, v)
            }),
        )
        .virtual_function(
            "OnKeyboard",
            of!(ScriptWndData, |s, w| {
                let v = w.on_keyboard_base(int_at(s, 2), int_at(s, 3));
                boolean(s, v)
            }),
        )
        .virtual_function(
            "Update",
            of!(ScriptWndData, |_s, w| {
                w.update_base();
                nothing()
            }),
        )
        .virtual_function(
            "Dispatch",
            of!(ScriptWndData, |s, w| {
                let v = w.dispatch_base(int_at(s, 2), int_at(s, 3));
                boolean(s, v)
            }),
        )
        .virtual_function(
            "NeedCursor",
            of!(ScriptWndData, |s, w| {
                let v = w.need_cursor();
                boolean(s, v)
            }),
        )
        .function(
            "GetButton",
            of!(ScriptWndData, |s, w| get_child::<ButtonData>(
                s,
                &w,
                class::BUTTON
            )),
        )
        .function(
            "GetMessageBox",
            of!(ScriptWndData, |s, w| get_child::<MessageBoxExData>(
                s,
                &w,
                class::MESSAGE_BOX_EX
            )),
        )
        .function(
            "GetCheckButton",
            of!(ScriptWndData, |s, w| get_child::<CheckButtonData>(
                s,
                &w,
                class::CHECK_BUTTON
            )),
        )
        .function(
            "GetStatic",
            of!(ScriptWndData, |s, w| get_child::<StaticData>(
                s,
                &w,
                class::STATIC
            )),
        )
        .function(
            "GetEditBox",
            of!(ScriptWndData, |s, w| get_child::<EditBoxData>(
                s,
                &w,
                class::EDIT_BOX
            )),
        )
        .function(
            "GetDialogWnd",
            of!(ScriptWndData, |s, w| get_child::<DialogWndData>(
                s,
                &w,
                class::DIALOG_WND
            )),
        )
        .function(
            "GetFrameWindow",
            of!(ScriptWndData, |s, w| get_child::<FrameWindowData>(
                s,
                &w,
                class::FRAME_WINDOW
            )),
        )
        .function(
            "GetFrameLineWnd",
            of!(ScriptWndData, |s, w| get_child::<FrameLineData>(
                s,
                &w,
                class::FRAME_LINE
            )),
        )
        .function(
            "GetProgressBar",
            of!(ScriptWndData, |s, w| get_child::<ProgressBarData>(
                s,
                &w,
                class::PROGRESS_BAR
            )),
        )
        .function(
            "GetTabControl",
            of!(ScriptWndData, |s, w| get_child::<TabControlData>(
                s,
                &w,
                class::TAB_CONTROL
            )),
        )
        .function(
            "GetListBox",
            of!(ScriptWndData, |s, w| get_child::<ListBoxData>(
                s,
                &w,
                class::LIST_BOX
            )),
        )
        .function(
            "GetListWnd",
            of!(ScriptWndData, |s, w| get_child::<ListBoxData>(
                s,
                &w,
                class::LIST_WND
            )),
        )
        .register()?;

    lua.class::<Ui<{ class::SHNIAGA }>>("CUIMMShniaga")
        .base::<Ui<{ class::WINDOW }>>()
        .constant("epi_main", 0.0)
        .constant("epi_new_game", 1.0)
        .constant("epi_new_network_game", 2.0)
        .function(
            "SetVisibleMagnifier",
            of!(ShniagaData, |s, w| {
                w.set_visible_magnifier(s.boolean(2));
                nothing()
            }),
        )
        .function(
            "SetPage",
            of!(ShniagaData, |s, w| {
                w.set_shniaga_page(page_of(int_at(s, 2)), &text_of(s, 3), &text_of(s, 4));
                nothing()
            }),
        )
        .function(
            "ShowPage",
            of!(ShniagaData, |s, w| {
                w.show_shniaga_page(page_of(int_at(s, 2)));
                nothing()
            }),
        )
        .register()?;
    Ok(())
}

/// Pushes the child of that name if it is of the class whose data is `D`.
fn get_child<D: 'static>(s: &mut Stack, w: &Wnd, kind: u16) -> Result<i32, String> {
    let child = match s.value(2) {
        Value::Str(name) => w
            .find_child(&name)
            .filter(|c| try_data::<D>(&**c).is_some()),
        _ => None,
    };
    push_window(s, child, kind)
}

fn message_box<R>(w: &Wnd, f: impl FnOnce(&MessageBoxEx) -> R) -> Option<R> {
    w.as_any().downcast_ref::<MessageBoxEx>().map(f)
}

fn register_holders(lua: &mut Lua) -> Result<(), String> {
    lua.class::<HolderHandle>("CDialogHolder")
        // `CDialogHolder::StartStopMenu`, the older games' name for showing and hiding
        // a dialog.
        .function(
            "start_stop_menu",
            f!(|s| {
                let holder = s.with(1, |h: &HolderHandle| h.0.clone()).map_err(q)?;
                let Ok(dialog) = window_at(s, 2) else {
                    return Ok(0);
                };
                if try_data::<DialogWndData>(&*dialog).is_none() {
                    return Ok(0);
                }
                if dialog.is_shown() {
                    holder.stop_dialog(&*dialog);
                } else {
                    holder.start_dialog(&dialog, s.boolean(3));
                }
                Ok(0)
            }),
        )
        .register()?;
    lua.class::<CustomStaticHandle>("SDrawStaticStruct")
        .property(
            "m_endTime",
            f!(|s| {
                let v = s
                    .with(1, |h: &CustomStaticHandle| h.0.end_time.get())
                    .map_err(q)?;
                number(s, f64::from(v))
            }),
            Some(f!(|s| {
                let v = number_at(s, 2);
                s.with(1, |h: &CustomStaticHandle| h.0.end_time.set(v))
                    .map_err(q)?;
                Ok(0)
            })),
        )
        .function(
            "wnd",
            f!(|s| {
                let w = s
                    .with(1, |h: &CustomStaticHandle| h.0.wnd.clone())
                    .map_err(q)?;
                push_window(s, Some(w), class::STATIC)
            }),
        )
        .register()?;
    let game_of = |s: &Stack| s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q);
    let _ = game_of;
    lua.class::<GameUiHandle>("CUIGameCustom")
        .base::<HolderHandle>()
        // A script passing nil for the id gets nothing.
        .function(
            "AddCustomStatic",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                let Value::Str(id) = s.value(2) else {
                    s.push(&Value::Nil);
                    return Ok(1);
                };
                let made = game.add_custom_static(&id, s.boolean(3));
                s.push_object(CustomStaticHandle(made))?;
                Ok(1)
            }),
        )
        .function(
            "GetCustomStatic",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                let found = match s.value(2) {
                    Value::Str(id) => game.get_custom_static(&id),
                    _ => None,
                };
                match found {
                    Some(found) => s.push_object(CustomStaticHandle(found))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "RemoveCustomStatic",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                if let Value::Str(id) = s.value(2) {
                    game.remove_custom_static(&id);
                }
                Ok(0)
            }),
        )
        .function(
            "HideActorMenu",
            f!(|s| {
                s.with(1, |h: &GameUiHandle| h.game.clone())
                    .map_err(q)?
                    .show_inventory(false);
                Ok(0)
            }),
        )
        .function(
            "HidePdaMenu",
            f!(|s| {
                s.with(1, |h: &GameUiHandle| h.game.clone())
                    .map_err(q)?
                    .show_pda(false, "");
                Ok(0)
            }),
        )
        .function("enable_fake_indicators", f!(|_s| Ok(0)))
        .function("update_fake_indicators", f!(|_s| Ok(0)))
        .function("show_messages", f!(|_s| Ok(0)))
        .function("hide_messages", f!(|_s| Ok(0)))
        .function("HideWheelMenu", f!(|_s| Ok(0)))
        .function(
            "AddCustomStaticStrelok",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                let made = game.add_custom_static("cs_strelok_health", true);
                s.push_object(CustomStaticHandle(made))?;
                Ok(1)
            }),
        )
        .function(
            "GetCustomStaticStrelok",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                match game.get_custom_static("cs_strelok_health") {
                    Some(found) => s.push_object(CustomStaticHandle(found))?,
                    None => s.push(&Value::Nil),
                }
                Ok(1)
            }),
        )
        .function(
            "RemoveCustomStaticStrelok",
            f!(|s| {
                let game = s.with(1, |h: &GameUiHandle| h.game.clone()).map_err(q)?;
                game.remove_custom_static("cs_strelok_health");
                Ok(0)
            }),
        )
        .register()?;
    register_faction_state(lua)?;
    lua.register(
        "get_hud",
        f!(|s| {
            let core = core(s)?;
            let game = core.game_ui();
            let holder = HolderHandle(game.holder.clone());
            s.push_object(GameUiHandle { game, holder })?;
            Ok(1)
        }),
    );
    // `level.start_stop_menu(dialog, hide the indicators)`: the older games' way to
    // put a script dialog over the game or take it off (`CUIGame`'s
    // `StartStopMenu`), such as a door's code pad or a sleep box.
    namespace_function(
        lua,
        "level",
        "start_stop_menu",
        f!(|s| {
            let core = core(s)?;
            let Ok(dialog) = window_at(s, 1) else {
                return Ok(0);
            };
            if try_data::<DialogWndData>(&*dialog).is_none() {
                return Ok(0);
            }
            let current = current_dialog_holder();
            if core.is_game_ui_active() && !core.is_main_menu_active() {
                set_current_dialog_holder(Some(&core.game_ui().holder));
            }
            if dialog.is_shown() {
                dialog.hide_dialog();
            } else {
                dialog.show_dialog(s.boolean(2));
            }
            set_current_dialog_holder(current.as_ref());
            Ok(0)
        }),
    );
    Ok(())
}

fn register_faction_state(lua: &mut Lua) -> Result<(), String> {
    macro_rules! str_prop {
        ($b:expr_2021, $name:literal, |$st:ident| $get:expr_2021, |$stm:ident, $val:ident| $set:expr_2021) => {
            $b.property(
                $name,
                f!(|s| {
                    let rc = s.with(1, |h: &ScriptFactionState| h.0.clone()).map_err(q)?;
                    let $st = rc.try_borrow().map_err(q)?;
                    text(s, $get)
                }),
                Some(f!(|s| {
                    let rc = s.with(1, |h: &ScriptFactionState| h.0.clone()).map_err(q)?;
                    let $val = text_of(s, 2);
                    let mut $stm = rc.try_borrow_mut().map_err(q)?;
                    $set;
                    Ok(0)
                })),
            )
        };
    }
    macro_rules! num_prop {
        ($b:expr_2021, $name:literal, |$st:ident| $get:expr_2021, |$stm:ident, $s:ident| $set:expr_2021) => {
            $b.property(
                $name,
                f!(|s| {
                    let rc = s.with(1, |h: &ScriptFactionState| h.0.clone()).map_err(q)?;
                    let $st = rc.try_borrow().map_err(q)?;
                    number(s, f64::from($get))
                }),
                Some(f!(|$s| {
                    let rc = $s
                        .with(1, |h: &ScriptFactionState| h.0.clone())
                        .map_err(q)?;
                    let mut $stm = rc.try_borrow_mut().map_err(q)?;
                    $set;
                    Ok(0)
                })),
            )
        };
    }

    let mut b = lua
        .class::<ScriptFactionState>("FactionState")
        .constructor(|_| Ok(ScriptFactionState::default()));
    b = str_prop!(b, "faction_id", |st| st.faction_id.clone(), |st, v| st
        .faction_id =
        v);
    b = str_prop!(b, "name", |st| st.name.clone(), |st, v| st.name = v);
    b = str_prop!(b, "icon", |st| st.icon.clone(), |st, v| st.icon = v);
    b = str_prop!(b, "icon_big", |st| st.icon_big.clone(), |st, v| st
        .icon_big =
        v);
    b = str_prop!(b, "target", |st| st.target.clone(), |st, v| st.target = v);
    b = str_prop!(b, "target_desc", |st| st.target_desc.clone(), |st, v| st
        .target_desc =
        v);
    b = str_prop!(b, "location", |st| st.location.clone(), |st, v| st
        .location =
        v);
    b = str_prop!(b, "war_state1", |st| st.war_state[0].clone(), |st, v| st
        .war_state[0] =
        v);
    b = str_prop!(b, "war_state2", |st| st.war_state[1].clone(), |st, v| st
        .war_state[1] =
        v);
    b = str_prop!(b, "war_state3", |st| st.war_state[2].clone(), |st, v| st
        .war_state[2] =
        v);
    b = str_prop!(b, "war_state4", |st| st.war_state[3].clone(), |st, v| st
        .war_state[3] =
        v);
    b = str_prop!(b, "war_state5", |st| st.war_state[4].clone(), |st, v| st
        .war_state[4] =
        v);
    b = str_prop!(
        b,
        "war_state_hint1",
        |st| st.war_state_hint[0].clone(),
        |st, v| st.war_state_hint[0] = v
    );
    b = str_prop!(
        b,
        "war_state_hint2",
        |st| st.war_state_hint[1].clone(),
        |st, v| st.war_state_hint[1] = v
    );
    b = str_prop!(
        b,
        "war_state_hint3",
        |st| st.war_state_hint[2].clone(),
        |st, v| st.war_state_hint[2] = v
    );
    b = str_prop!(
        b,
        "war_state_hint4",
        |st| st.war_state_hint[3].clone(),
        |st, v| st.war_state_hint[3] = v
    );
    b = str_prop!(
        b,
        "war_state_hint5",
        |st| st.war_state_hint[4].clone(),
        |st, v| st.war_state_hint[4] = v
    );
    b = num_prop!(b, "member_count", |st| st.member_count, |st, s| st
        .member_count =
        int_at(s, 2));
    b = num_prop!(b, "resource", |st| st.resource, |st, s| st.resource =
        number_at(s, 2));
    b = num_prop!(b, "power", |st| st.power, |st, s| st.power =
        number_at(s, 2));
    b = num_prop!(b, "bonus", |st| st.bonus, |st, s| st.bonus = int_at(s, 2));
    b = num_prop!(b, "actor_goodwill", |st| st.actor_goodwill, |st, s| st
        .actor_goodwill =
        int_at(s, 2));
    b.register()
}

fn register_xml_init(lua: &mut Lua) -> Result<(), String> {
    lua.class::<XmlInitHandle>("CScriptXmlInit")
        .constructor(|_| Ok(XmlInitHandle::default()))
        .function(
            "ParseFile",
            f!(|s| {
                let xml = xml_of(s)?;
                let Value::Str(file) = s.value(2) else {
                    return Ok(0);
                };
                let loaded = with_ui(|ui| ui.load_xml(&mut xml.borrow_mut(), &file, "ui"));
                if loaded == Some(false) {
                    with_ui(|ui| ui.warn(&format!("UI XML file not found: {file}")));
                }
                Ok(0)
            }),
        )
        .function("ParseShTexInfo", f!(|_s| Ok(0)))
        .function(
            "InitWindow",
            f!(|s| {
                let xml = xml_of(s)?;
                let (Value::Str(path), Ok(w)) = (s.value(2), window_at(s, 4)) else {
                    return Ok(0);
                };
                xml_init::init_window(&xml.borrow(), &path, int_at(s, 3), &*w, false);
                Ok(0)
            }),
        )
        .function(
            "InitStatic",
            f!(|s| xml_control(
                s,
                "static",
                class::STATIC,
                |n| Static::new(n),
                |x, p, w| {
                    xml_init::init_static(x, p, 0, w, true, false);
                }
            )),
        )
        .function(
            "InitAnimStatic",
            f!(|s| xml_control(
                s,
                "anim_static",
                class::STATIC,
                |n| Static::new(n),
                |x, p, w| {
                    xml_init::init_static(x, p, 0, w, true, false);
                }
            )),
        )
        .function(
            "InitTextWnd",
            f!(|s| xml_control(
                s,
                "text",
                class::STATIC,
                |n| Static::new(n),
                |x, p, w| {
                    xml_init::init_static(x, p, 0, w, true, true);
                }
            )),
        )
        .function(
            "InitLabel",
            f!(|s| xml_control(
                s,
                "static",
                class::STATIC,
                |n| Static::new(n),
                |x, p, w| {
                    xml_init::init_static(x, p, 0, w, true, false);
                }
            )),
        )
        .function(
            "InitButton",
            f!(|s| xml_control(
                s,
                "button",
                class::BUTTON,
                |n| Button::new(n),
                |x, p, w| {
                    xml_init::init_button(x, p, 0, w);
                }
            )),
        )
        .function(
            "Init3tButton",
            f!(|s| xml_control(
                s,
                "button",
                class::BUTTON_3T,
                |n| Button3t::new(n),
                |x, p, w| {
                    xml_init::init_3t_button(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitCheck",
            f!(|s| xml_control(
                s,
                "check",
                class::CHECK_BUTTON,
                |n| CheckButton::new(n),
                |x, p, w| {
                    xml_init::init_check(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitFrame",
            f!(|s| xml_control(
                s,
                "frame",
                class::FRAME_WINDOW,
                |n| FrameWindow::new(n),
                |x, p, w| {
                    xml_init::init_frame_window(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitFrameLine",
            f!(|s| xml_control(
                s,
                "frame_line",
                class::FRAME_LINE,
                |n| FrameLine::new(n),
                |x, p, w| {
                    xml_init::init_frame_line(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitProgressBar",
            f!(|s| xml_control(
                s,
                "progress",
                class::PROGRESS_BAR,
                |n| ProgressBar::new(n),
                |x, p, w| {
                    xml_init::init_progress_bar(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitScrollView",
            f!(|s| xml_control(
                s,
                "scroll_view",
                class::SCROLL_VIEW,
                |n| ScrollView::new(n),
                |x, p, w| {
                    xml_init::init_scroll_view(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitListBox",
            f!(|s| xml_control(
                s,
                "list_box",
                class::LIST_BOX,
                |n| ListBox::new(n),
                |x, p, w| {
                    xml_init::init_list_box(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitList",
            f!(|s| xml_control(
                s,
                "list",
                class::LIST_WND,
                |n| ListBox::new(n),
                |x, p, w| {
                    xml_init::init_list_box(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitTab",
            f!(|s| xml_control(
                s,
                "tab",
                class::TAB_CONTROL,
                |n| TabControl::new(n),
                |x, p, w| {
                    xml_init::init_tab_control(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitEditBox",
            f!(|s| xml_control(
                s,
                "edit",
                class::EDIT_BOX,
                |n| EditBox::new(n),
                |x, p, w| {
                    xml_init::init_edit_box(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitComboBox",
            f!(|s| xml_control(
                s,
                "combo",
                class::COMBO_BOX,
                |n| ComboBox::new(n),
                |x, p, w| {
                    xml_init::init_combo_box(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitTrackBar",
            f!(|s| xml_control(
                s,
                "track",
                class::TRACK_BAR,
                |n| TrackBar::new(n),
                |x, p, w| {
                    xml_init::init_track_bar(x, p, 0, w);
                }
            )),
        )
        .function(
            "InitKeyBinding",
            f!(|s| {
                let xml = xml_of(s)?;
                let path = text_of(s, 2);
                let parent = window_at(s, 3).ok();
                let bindings = core(s).ok().map(Core::bindings);
                let control = KeyBinding::new();
                control.init_key_binding_from_xml(&xml.borrow(), &path, bindings.as_ref());
                let control = attach(control, parent);
                push_window(s, Some(control), class::WINDOW)
            }),
        )
        .function(
            "InitMMShniaga",
            f!(|s| {
                let xml = xml_of(s)?;
                let path = match s.value(2) {
                    Value::Str(path) => path,
                    _ => "shniaga_wnd".to_string(),
                };
                let parent = window_at(s, 3).ok();
                let control = MMShniaga::new();
                let mut state = MenuGameState::default();
                if let Ok(core) = core(s) {
                    state.level_loaded = !core.level_name().is_empty();
                    let bindings = core.bindings();
                    *control.sh().is_binded.borrow_mut() =
                        Some(Rc::new(move |action: &str, dik: i32| {
                            bindings
                                .try_borrow()
                                .is_ok_and(|keys| keys.is_binded(action, dik))
                        }));
                }
                control.init_shniaga(&xml.borrow(), &path, &state);
                let control = attach(control, parent);
                push_window(s, Some(control), class::SHNIAGA)
            }),
        )
        .function(
            "InitAutoStaticGroup",
            f!(|s| {
                let xml = xml_of(s)?;
                if let Ok(w) = window_at(s, 3) {
                    xml_init::init_auto_static_group(&xml.borrow(), &text_of(s, 2), 0, &*w);
                }
                Ok(0)
            }),
        )
        .register()
}

fn options(f: impl FnOnce(&str), s: &Stack) {
    f(&text_of(s, 2));
}

fn register_menu(lua: &mut Lua) -> Result<(), String> {
    let mut events = lua.class::<UiEvents>("ui_events");
    use noolith_data::ui::window::msg::*;
    for (name, value) in [
        ("WINDOW_LBUTTON_DOWN", WINDOW_LBUTTON_DOWN),
        ("WINDOW_RBUTTON_DOWN", WINDOW_RBUTTON_DOWN),
        ("WINDOW_LBUTTON_UP", WINDOW_LBUTTON_UP),
        ("WINDOW_RBUTTON_UP", WINDOW_RBUTTON_UP),
        ("WINDOW_MOUSE_MOVE", WINDOW_MOUSE_MOVE),
        ("WINDOW_LBUTTON_DB_CLICK", WINDOW_LBUTTON_DB_CLICK),
        ("WINDOW_KEY_PRESSED", WINDOW_KEY_PRESSED),
        ("WINDOW_KEY_RELEASED", WINDOW_KEY_RELEASED),
        ("WINDOW_MOUSE_CAPTURE_LOST", WINDOW_MOUSE_CAPTURE_LOST),
        ("WINDOW_KEYBOARD_CAPTURE_LOST", WINDOW_KEYBOARD_CAPTURE_LOST),
        ("STATIC_FOCUS_RECEIVED", WINDOW_FOCUS_RECEIVED),
        ("STATIC_FOCUS_LOST", WINDOW_FOCUS_LOST),
        ("BUTTON_CLICKED", BUTTON_CLICKED),
        ("BUTTON_DOWN", BUTTON_DOWN),
        ("TAB_CHANGED", TAB_CHANGED),
        ("CHECK_BUTTON_SET", CHECK_BUTTON_SET),
        ("CHECK_BUTTON_RESET", CHECK_BUTTON_RESET),
        ("RADIOBUTTON_SET", RADIOBUTTON_SET),
        ("SCROLLBOX_MOVE", SCROLLBOX_MOVE),
        ("SCROLLBAR_VSCROLL", SCROLLBAR_VSCROLL),
        ("SCROLLBAR_HSCROLL", SCROLLBAR_HSCROLL),
        ("LIST_ITEM_CLICKED", LIST_ITEM_CLICKED),
        ("LIST_ITEM_SELECT", LIST_ITEM_SELECT),
        ("LIST_ITEM_UNSELECT", LIST_ITEM_UNSELECT),
        ("PROPERTY_CLICKED", PROPERTY_CLICKED),
        ("MESSAGE_BOX_OK_CLICKED", MESSAGE_BOX_OK_CLICKED),
        ("MESSAGE_BOX_YES_CLICKED", MESSAGE_BOX_YES_CLICKED),
        ("MESSAGE_BOX_NO_CLICKED", MESSAGE_BOX_NO_CLICKED),
        ("MESSAGE_BOX_CANCEL_CLICKED", MESSAGE_BOX_CANCEL_CLICKED),
        ("MESSAGE_BOX_COPY_CLICKED", MESSAGE_BOX_COPY_CLICKED),
        (
            "MESSAGE_BOX_QUIT_GAME_CLICKED",
            MESSAGE_BOX_QUIT_GAME_CLICKED,
        ),
        ("MESSAGE_BOX_QUIT_WIN_CLICKED", MESSAGE_BOX_QUIT_WIN_CLICKED),
        ("EDIT_TEXT_COMMIT", EDIT_TEXT_COMMIT),
        ("MAIN_MENU_RELOADED", MAIN_MENU_RELOADED),
    ] {
        events = events.constant(name, f64::from(value));
    }
    events.register()?;

    lua.class::<MainMenuHandle>("CMainMenu")
        .function(
            "GetGSVer",
            f!(|s| {
                let v = core(s)?.main_menu().version.borrow().clone();
                text(s, v)
            }),
        )
        .function("GetPlayerName", f!(|s| text(s, "Player".to_string())))
        .function("GetCDKey", f!(|s| text(s, String::new())))
        .function(
            "GetLoginMngr",
            f!(|s| {
                s.push_object(LoginManager)?;
                Ok(1)
            }),
        )
        .function(
            "GetAccountMngr",
            f!(|s| {
                s.push_object(AccountManager)?;
                Ok(1)
            }),
        )
        .function(
            "GetProfileStore",
            f!(|s| {
                s.push_object(ProfileStore)?;
                Ok(1)
            }),
        )
        .function(
            "GetPatchProgress",
            f!(|s| {
                s.push_object(PatchProgress)?;
                Ok(1)
            }),
        )
        .function("CancelDownload", f!(|_s| Ok(0)))
        .function(
            "IsActive",
            f!(|s| {
                let v = core(s)?.is_main_menu_active();
                boolean(s, v)
            }),
        )
        .register()?;
    lua.class::<LoginManager>("login_manager")
        .function(
            "get_current_profile",
            f!(|s| {
                s.push(&Value::Nil);
                Ok(1)
            }),
        )
        .function("logout", f!(|_s| Ok(0)))
        .function("get_nick_from_registry", f!(|s| text(s, String::new())))
        .function("get_remember_me_from_registry", f!(|s| boolean(s, false)))
        .register()?;
    lua.class::<AccountManager>("account_manager").register()?;
    lua.class::<ProfileStore>("profile_store").register()?;
    lua.class::<PatchProgress>("Patch_Dawnload_Progress")
        .function("GetInProgress", f!(|s| boolean(s, false)))
        .function("GetProgress", f!(|s| number(s, 0.0)))
        .function("GetStatus", f!(|s| text(s, String::new())))
        .function("GetFlieName", f!(|s| text(s, String::new())))
        .register()?;
    // `COptionsManager`: the option controls by group, on the engine's console
    // variables.
    lua.class::<OptionsHandle>("COptionsManager")
        .constructor(|_| Ok(OptionsHandle))
        .function(
            "SaveBackupValues",
            f!(|s| {
                core(s)?.ui_context();
                options(options_save_backup_values, s);
                Ok(0)
            }),
        )
        .function(
            "SetCurrentValues",
            f!(|s| {
                core(s)?.ui_context();
                options(options_set_current_values, s);
                Ok(0)
            }),
        )
        .function(
            "SaveValues",
            f!(|s| {
                core(s)?.ui_context();
                options(options_save_values, s);
                Ok(0)
            }),
        )
        .function(
            "UndoGroup",
            f!(|s| {
                core(s)?.ui_context();
                options(options_undo_group, s);
                Ok(0)
            }),
        )
        .function(
            "OptionsPostAccept",
            f!(|s| {
                core(s)?.ui_context();
                with_ui(|ui| ui.options.options_post_accept());
                Ok(0)
            }),
        )
        .function(
            "SendMessage2Group",
            f!(|s| {
                core(s)?.ui_context();
                options_send_message_to_group(&text_of(s, 2), &text_of(s, 3));
                Ok(0)
            }),
        )
        .function(
            "NeedSystemRestart",
            f!(|s| {
                core(s)?.ui_context();
                let v = with_ui(|ui| ui.options.need_system_restart()).unwrap_or(false);
                boolean(s, v)
            }),
        )
        .function(
            "NeedVidRestart",
            f!(|s| {
                core(s)?.ui_context();
                let v = with_ui(|ui| ui.options.need_vid_restart()).unwrap_or(false);
                boolean(s, v)
            }),
        )
        .function(
            "IsGroupChanged",
            f!(|s| {
                core(s)?.ui_context();
                let v = options_is_group_changed(&text_of(s, 2));
                boolean(s, v)
            }),
        )
        .register()?;

    lua.register(
        "dik_to_bind",
        f!(|s| {
            let core = core(s)?;
            let action = core.bindings().borrow().action_of_key(int_at(s, 1));
            number(s, f64::from(KeyBindings::action_id(&action)))
        }),
    );
    lua.register(
        "bind_to_dik",
        f!(|s| {
            let core = core(s)?;
            let dik = core
                .bindings()
                .borrow()
                .key_of_action(&KeyBindings::action_name(int_at(s, 1)));
            number(s, f64::from(dik))
        }),
    );
    lua.register(
        "time_global_async",
        f!(|s| {
            let v = core(s)?.host().time_global();
            number(s, f64::from(v))
        }),
    );
    lua.register(
        "is_enough_address_space_available",
        f!(|s| boolean(s, true)),
    );
    namespace_function(
        lua,
        "main_menu",
        "get_main_menu",
        f!(|s| {
            core(s)?;
            s.push_object(MainMenuHandle)?;
            Ok(1)
        }),
    );

    // `DIK_keys` and `key_bindings`: every key and action by name.
    let mut dik = lua.class::<DikKeys>("DIK_keys");
    for (name, code) in all_keys() {
        dik = dik.constant(&name, f64::from(code));
    }
    // The mouse buttons as the scripts' `MOUSE_1` .. `MOUSE_3`.
    dik = dik
        .constant("MOUSE_1", f64::from(0x100))
        .constant("MOUSE_2", f64::from(0x101))
        .constant("MOUSE_3", f64::from(0x102));
    dik.register()?;
    let mut keys = lua.class::<KeyBindingsTable>("key_bindings");
    for id in 0.. {
        let name = KeyBindings::action_name(id);
        if name.is_empty() {
            break;
        }
        keys = keys.constant(&name, f64::from(id));
    }
    keys.register()?;

    // The sequences of game_tutorials.xml (`CUISequencer`).
    namespace_function(
        lua,
        "game",
        "start_tutorial",
        f!(|s| {
            let core = core(s)?;
            core.start_tutorial(&text_of(s, 1));
            Ok(0)
        }),
    );
    namespace_function(
        lua,
        "game",
        "stop_tutorial",
        f!(|s| {
            core(s)?.stop_tutorial();
            Ok(0)
        }),
    );
    namespace_function(
        lua,
        "game",
        "has_active_tutorial",
        f!(|s| {
            let v = core(s)?.has_active_tutorial();
            boolean(s, v)
        }),
    );
    let _ = c_int::default();
    Ok(())
}
