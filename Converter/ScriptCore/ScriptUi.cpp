// The UI as the scripts see it (OpenXRay xrUICore/ui_export_script.cpp, xrGame/ui_export_script.cpp,
// xrGame/ui/UIScriptWnd_script.cpp, xrGame/ScriptXMLInit.cpp): CUIWindow and the controls,
// CScriptXmlInit, CUIScriptWnd (the dialogs the scripts derive from), ui_events, the keys, and the
// main menu (CMainMenu, "main_menu on/off"), on the UI core in NoolithData/Ui.

#include "Compiler.h"

#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include "NoolithData/Ui/UiDialog.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiKeyBinding.h"
#include "NoolithData/Ui/UiSequencer.h"
#include "NoolithData/Ui/UiMainMenu.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cstring>

namespace noolith::script
{
using namespace noolith::ui;

// --- Engine glue -------------------------------------------------------------------------------

void Engine::UiDeleter::operator()(ui::Context* context) const { delete context; }
void Engine::UiDeleter::operator()(ui::MainMenu* menu) const { delete menu; }
void Engine::UiDeleter::operator()(ui::KeyBindings* keys) const { delete keys; }
void Engine::UiDeleter::operator()(ui::GameUi* game) const { delete game; }

ui::GameUi& Engine::GameUi()
{
    if (!gameUi)
    {
        UiContext();
        // The main menu's holder stays the current one while it's up; the game's is made aside.
        ui::DialogHolder* current = ui::CurrentDialogHolder();
        gameUi.reset(new ui::GameUi());
        ui::SetCurrentDialogHolder(current);
        gameUi->SetBindings(&Bindings());
        gameUi->Init();
        gameUi->SetActor(gameActor);
        gameUi->hudVisible = hudVisible;
        gameUi->onNightVision = [this] { SwitchNightVision(); };
        for (const std::string& w : uiContext->Warnings())
            host.Log(LogLevel::Detail, "UI: " + w);
    }
    // The custom statics' end times are in the scripts' clock.
    gameUi->SetTimeGlobal(host.TimeGlobal());
    return *gameUi;
}

void Engine::SetHudVisible(bool visible)
{
    hudVisible = visible;
    if (gameUi)
        gameUi->hudVisible = visible;
}

void Engine::SetGameActor(game::Actor* actor)
{
    gameActor = actor;
    if (gameUi)
        gameUi->SetActor(actor);
}

ui::Context& Engine::UiContext()
{
    if (!uiContext)
    {
        uiContext.reset(new ui::Context());
        const FrameInfo frame = host.Frame();
        ui::FileSystem fs;
        // The UI asks for "configs/..."; Shadow of Chernobyl's folder is "config" (configDir knows).
        const std::string root = dataDir, configs = configDir;
        auto onDisk = [root, configs](const std::string& path) {
            if (path == "configs" || path.rfind("configs/", 0) == 0)
                return configs + path.substr(7);
            return root + "/" + path;
        };
        fs.read = [this, onDisk](const std::string& path, std::string& text) { return host.ReadFile(onDisk(path), text); };
        fs.list = [this, onDisk](const std::string& folder, const std::string& mask) { return host.ListFiles(onDisk(folder), mask); };
        uiContext->Load(fs, static_cast<float>(frame.width), static_cast<float>(frame.height));
        uiContext->console = &console;
        uiContext->playSound = [this](const std::string& sound) { host.PlayUiSound(sound); };
        uiContext->textureSize = [this](const std::string& texture) {
            float w = 0.0f, h = 0.0f;
            host.TextureSize(texture, w, h);
            return ui::Vec2(w, h);
        };
        for (const std::string& w : uiContext->Warnings())
            host.Log(LogLevel::Warning, "UI: " + w);
    }
    return *uiContext;
}

ui::KeyBindings& Engine::Bindings()
{
    if (!bindings)
    {
        bindings.reset(new ui::KeyBindings());
        bindings->Load(UiContext().fs);
        UiContext().strings.actionKey = [this](const std::string& action) {
            const int dik = bindings ? bindings->Key(action, 0) : 0;
            return dik ? ui::KeyDisplayName(dik) : std::string();
        };
        // The player's own bindings (user.ltx's bind lines) over the defaults.
        std::string userConfig;
        if (host.ReadUserConfig(userConfig))
        {
            std::size_t start = 0;
            while (start < userConfig.size())
            {
                std::size_t end = userConfig.find('\n', start);
                if (end == std::string::npos)
                    end = userConfig.size();
                std::string line = userConfig.substr(start, end - start);
                if (!line.empty() && line.back() == '\r')
                    line.pop_back();
                bindings->Execute(line);
                start = end + 1;
            }
        }
    }
    return *bindings;
}

ui::MainMenu& Engine::MainMenu()
{
    if (!mainMenu)
    {
        UiContext();
        mainMenu.reset(new ui::MainMenu());
        mainMenu->createStartDialog = [this]() -> ui::DialogWnd* {
            // CMainMenu::ReloadUI: NEW_INSTANCE(MAIN_MNU), the scripts' main_menu class.
            const ObjectFactory::Item* item = factory->Find(MakeClsid("MAIN_MNU"));
            if (!item || !item->script || !item->client.is_valid())
            {
                host.Log(LogLevel::Error, "Main menu: no MAIN_MNU class registered (class_registrator)");
                return nullptr;
            }
            try
            {
                luabind::object serverClass = item->client;
                luabind::object instance = serverClass();
                ui::ScriptWnd* wnd = luabind::object_cast_nothrow<ui::ScriptWnd*>(instance, static_cast<ui::ScriptWnd*>(nullptr));
                if (!wnd)
                {
                    host.Log(LogLevel::Error, "Main menu: " + item->clientClass + " isn't a CUIScriptWnd");
                    return nullptr;
                }
                startDialogObject = std::make_shared<luabind::object>(instance);
                return wnd;
            }
            catch (const std::exception& e)
            {
                host.Log(LogLevel::Error, std::string("Main menu: ") + item->clientClass + ": " + e.what());
                return nullptr;
            }
        };
        mainMenu->destroyStartDialog = [this](ui::DialogWnd*) {
            startDialogObject.reset();
            if (L)
                lua_gc(L, LUA_GCCOLLECT, 0);
        };
    }
    return *mainMenu;
}

bool Engine::ActivateMainMenu(bool activate)
{
    ui::MainMenu& menu = MainMenu();
    menu.Activate(activate);
    return menu.IsActive() == activate;
}

bool Engine::IsMainMenuActive() const { return mainMenu && mainMenu->IsActive(); }

void Engine::UiFrame(uint32_t timeMs)
{
    if (!uiContext)
        return;
    uiContext->timeMs = timeMs;
    uiContext->draw.Clear();
    const bool menu = mainMenu && mainMenu->IsActive();
    if (menu)
    {
        try
        {
            mainMenu->OnFrame();
            mainMenu->OnRender();
        }
        catch (const std::exception& e)
        {
            host.Log(LogLevel::Error, std::string("UI: ") + e.what());
        }
    }
    else if (gameUiActive && gameActor)
    {
        ui::GameUi& game = GameUi();
        ui::DialogHolder* current = ui::CurrentDialogHolder();
        ui::SetCurrentDialogHolder(&game);
        game.SetGameTime(host.GameTime());
        game.OnFrame();
        game.Render();
        ui::SetCurrentDialogHolder(current);
    }
    // The sequence playing (a film, slides, tips) over them; under the main menu unless it says otherwise.
    if (tutorial)
    {
        try
        {
            tutorial->OnFrame(static_cast<float>(timeMs) / 1000.0f);
            if (tutorial->IsActive() && (!menu || tutorial->OverMainMenu()))
                tutorial->Draw();
        }
        catch (const std::exception& e)
        {
            host.Log(LogLevel::Error, std::string("sequence: ") + e.what());
        }
    }
}

void Engine::UiDeleter::operator()(ui::Sequencer* sequencer) const { delete sequencer; }

bool Engine::StartTutorial(const std::string& name)
{
    if (name.empty())
        return false;
    // (X-Ray's start_tutorial stops the one playing first.)
    if (tutorial && tutorial->IsActive())
        tutorial->Stop();
    if (!tutorial)
    {
        tutorial.reset(new ui::Sequencer());
        tutorial->host.call = [this](const std::string& function) {
            std::string error;
            if (!CallFunction(function, error))
                host.Log(LogLevel::Error, "sequence: " + error);
        };
        tutorial->host.check = [this](const std::string& function) {
            const int top = lua_gettop(L);
            int index = 0;
            bool result = true;
            std::string error;
            if (FunctionObject(function, LUA_TFUNCTION, index) && Call(0, 1, error))
                result = lua_toboolean(L, -1) != 0;
            lua_settop(L, top);
            return result;
        };
        tutorial->host.frame = [this](const std::string& function, float factor) {
            const int top = lua_gettop(L);
            int index = 0;
            std::string error;
            if (FunctionObject(function, LUA_TFUNCTION, index))
            {
                lua_pushnumber(L, factor);
                Call(1, 0, error);
            }
            lua_settop(L, top);
        };
        tutorial->host.playSound = [this](const std::string& sound) {
            const uint32_t length = host.SoundLength(sound);
            SoundPlay play;
            play.name = sound;
            if (const uint32_t handle = host.StartSound(play))
                tutorialSounds[sound] = handle;
            return static_cast<float>(length) / 1000.0f;
        };
        tutorial->host.stopSound = [this](const std::string& sound) {
            const auto it = tutorialSounds.find(sound);
            if (it == tutorialSounds.end())
                return;
            host.StopSound(it->second, false);
            tutorialSounds.erase(it);
        };
        tutorial->host.videoLength = [this](const std::string& texture) { return host.VideoLength(texture); };
        tutorial->host.pause = [this](bool paused) { host.SetPaused(paused); };
        tutorial->host.paused = [this] { return host.IsPaused(); };
        tutorial->host.gameWindowShown = [this] { return gameUi && gameUiActive && gameUi->AnyDialog(); };
        tutorial->host.showPda = [this](const std::string& section) {
            if (!gameUi || !gameUiActive)
                return;
            // pda_map, pda_tasks, ...: the PDA opens on that page; no section closes it.
            if (section.empty())
            {
                if (gameUi->IsPdaShown())
                    gameUi->ShowPda(false);
            }
            else
                gameUi->ShowPda(true, section == "pda_map" ? "eptMap" : section == "pda_tasks" ? "eptTasks" : section == "pda_fraction_war" ? "eptFractionWar"
                    : section == "pda_statistics" ? "eptStatistics" : section == "pda_ranking" ? "eptRanking" : section == "pda_logs" ? "eptLogs" : "");
        };
    }
    tutorial->bindings = &Bindings();
    UiContext();
    const bool started = tutorial->Start(name, uiContext ? static_cast<float>(uiContext->timeMs) / 1000.0f : 0.0f);
    if (!started)
        host.Log(LogLevel::Warning, "sequence: game_tutorials.xml has no \"" + name + "\"");
    return started;
}

void Engine::StopTutorial()
{
    if (tutorial && tutorial->IsActive())
        tutorial->Stop();
}

bool Engine::HasActiveTutorial() const { return tutorial && tutorial->IsActive(); }

bool Engine::TutorialKey(int dik) { return tutorial && tutorial->IsActive() && tutorial->OnKeyPress(dik); }

void Engine::ExecuteConsole(const std::string& command)
{
    std::string text = command;
    const auto end = text.find_last_not_of(" \t\r\n");
    text = end == std::string::npos ? std::string() : text.substr(0, end + 1);
    if (text.empty())
        return;
    // The console's variables ("snd_volume_eff 0.5"), then the commands the engine answers itself.
    if (console.Execute(text))
        return;
    if (text == "cfg_save" || text.rfind("cfg_save ", 0) == 0)
    {
        host.WriteUserConfig(console.SaveText() + (bindings ? Bindings().SaveText() : std::string()));
        return;
    }
    if (text.rfind("bind ", 0) == 0 || text.rfind("bind_sec ", 0) == 0 || text.rfind("unbind ", 0) == 0 || text == "unbindall")
    {
        Bindings().Execute(text);
        return;
    }
    if (text == "default_controls")
    {
        Bindings().UnbindAll();
        Bindings().Load(UiContext().fs);
        return;
    }
    if (text == "main_menu" || text.rfind("main_menu ", 0) == 0)
    {
        const std::string arg = text.size() > 10 ? text.substr(10) : std::string();
        const bool on = arg.empty() ? !IsMainMenuActive() : (arg == "on" || arg == "1");
        ActivateMainMenu(on);
        return;
    }
    if (host.ExecuteConsole(text))
        return;
    host.Log(LogLevel::Detail, "console: " + text);
}

namespace
{
// --- Lua-facing wrappers -----------------------------------------------------------------------

Frect ToFrect(const Rect& r) { return Frect().set(r.x1, r.y1, r.x2, r.y2); }
Rect FromFrect(const Frect& r) { return Rect(r.x1, r.y1, r.x2, r.y2); }
Fvector2 ToFvector2(const Vec2& v) { return Fvector2().set(v.x, v.y); }

// Fonts: the scripts hold CGameFont pointers.
Font* FontPtr(const Font* f) { return const_cast<Font*>(f); }

TextAlign ToTextAlign(int a) { return a == 1 ? TextAlign::Right : a == 2 ? TextAlign::Center : TextAlign::Left; }
VTextAlign ToVTextAlign(int a) { return a == 1 ? VTextAlign::Center : a == 2 ? VTextAlign::Bottom : VTextAlign::Top; }

/** CUIWindow the scripts derive from (opt_video and such), with the Lua object as its identity. */
class WindowWrapper : public Window, public luabind::wrap_base
{
public:
    WindowWrapper() : Window("CUIWindow") {}
};

/** CUIListBoxItem the scripts derive from (load_item), made with a height. */
class ListBoxItemWrapper : public ListBoxItem, public luabind::wrap_base
{
public:
    explicit ListBoxItemWrapper(float height) : ListBoxItem(height) {}
};

/** CUIScriptWnd: the scripts' dialogs; OnKeyboard, Update, Dispatch and NeedCursor go to Lua. */
class ScriptWndWrapper : public ScriptWnd, public luabind::wrap_base
{
public:
    bool OnKeyboardAction(int dik, int action) override { return luabind::call_member<bool>(this, "OnKeyboard", dik, action); }
    static bool OnKeyboard_static(ScriptWnd* self, int dik, int action) { return self->OnKeyboardBase(dik, action); }
    void Update() override { luabind::call_member<void>(this, "Update"); }
    static void Update_static(ScriptWnd* self) { self->UpdateBase(); }
    bool Dispatch(int cmd, int param) override { return luabind::call_member<bool>(this, "Dispatch", cmd, param); }
    static bool Dispatch_static(ScriptWnd* self, int cmd, int param) { return self->DispatchBase(cmd, param); }
    bool NeedCursor() const override
    {
        return luabind::call_member<bool>(const_cast<ScriptWndWrapper*>(this), "NeedCursor") || ScriptWnd::NeedCursor();
    }
    static bool NeedCursor_static(const ScriptWnd* self) { return self->ScriptWnd::NeedCursor(); }
};

// The script window's named callbacks: AddCallback(name, event, function [, self]).
void ScriptWndAddCallback(ScriptWnd* self, const char* name, int msg, const luabind::object& function, const luabind::object& object)
{
    if (!self || !name)
        return;
    luabind::object f = function;
    luabind::object o = object;
    self->AddCallback(name, msg, [f, o]() mutable {
        try
        {
            if (o.is_valid() && luabind::type(o) != LUA_TNIL)
                f(o);
            else
                f();
        }
        catch (const std::exception& e)
        {
            if (Engine* engine = Engine::Get(f.interpreter()))
                engine->Log(LogLevel::Error, std::string("UI callback: ") + e.what());
        }
    });
}

void ScriptWndAddCallback3(ScriptWnd* self, const char* name, int msg, const luabind::object& function)
{
    ScriptWndAddCallback(self, name, msg, function, luabind::object());
}

// CScriptXmlInit: makes controls from a UI XML file and attaches them to a parent.
class ScriptXmlInit
{
public:
    void ParseFile(const char* file)
    {
        if (!HasUI() || !file)
            return;
        if (!UI().LoadXml(xml, file))
            UI().Warn(std::string("UI XML file not found: ") + file);
    }
    void ParseShTexInfo(const char*) {}

    template <class T>
    T* Attach(T* control, Window* parent)
    {
        control->SetAutoDelete(true);
        if (ScrollView* view = dynamic_cast<ScrollView*>(parent))
            view->AddWindow(control, true);
        else if (parent)
            parent->AttachChild(control);
        return control;
    }

    void InitWindow(const char* path, int index, Window* w)
    {
        if (w && path)
            XmlInit::InitWindow(xml, path, index, w);
    }
    Static* InitStatic(const char* path, Window* parent)
    {
        Static* s = new Static(path ? path : "static");
        XmlInit::InitStatic(xml, path ? path : "", 0, s);
        return Attach(s, parent);
    }
    Static* InitTextWnd(const char* path, Window* parent)
    {
        Static* s = new Static(path ? path : "text");
        XmlInit::InitStatic(xml, path ? path : "", 0, s, true, true);
        return Attach(s, parent);
    }
    Button* InitButton(const char* path, Window* parent)
    {
        Button* b = new Button(path ? path : "button");
        XmlInit::InitButton(xml, path ? path : "", 0, b);
        return Attach(b, parent);
    }
    Button3t* Init3tButton(const char* path, Window* parent)
    {
        Button3t* b = new Button3t(path ? path : "button");
        XmlInit::Init3tButton(xml, path ? path : "", 0, b);
        return Attach(b, parent);
    }
    CheckButton* InitCheck(const char* path, Window* parent)
    {
        CheckButton* b = new CheckButton(path ? path : "check");
        XmlInit::InitCheck(xml, path ? path : "", 0, b);
        return Attach(b, parent);
    }
    FrameWindow* InitFrame(const char* path, Window* parent)
    {
        FrameWindow* f = new FrameWindow(path ? path : "frame");
        XmlInit::InitFrameWindow(xml, path ? path : "", 0, f);
        return Attach(f, parent);
    }
    FrameLine* InitFrameLine(const char* path, Window* parent)
    {
        FrameLine* f = new FrameLine(path ? path : "frame_line");
        XmlInit::InitFrameLine(xml, path ? path : "", 0, f);
        return Attach(f, parent);
    }
    ProgressBar* InitProgressBar(const char* path, Window* parent)
    {
        ProgressBar* p = new ProgressBar(path ? path : "progress");
        XmlInit::InitProgressBar(xml, path ? path : "", 0, p);
        return Attach(p, parent);
    }
    ScrollView* InitScrollView(const char* path, Window* parent)
    {
        ScrollView* v = new ScrollView(path ? path : "scroll_view");
        XmlInit::InitScrollView(xml, path ? path : "", 0, v);
        return Attach(v, parent);
    }
    ListBox* InitListBox(const char* path, Window* parent)
    {
        ListBox* l = new ListBox(path ? path : "list_box");
        XmlInit::InitListBox(xml, path ? path : "", 0, l);
        return Attach(l, parent);
    }
    TabControl* InitTab(const char* path, Window* parent)
    {
        TabControl* t = new TabControl(path ? path : "tab");
        XmlInit::InitTabControl(xml, path ? path : "", 0, t);
        return Attach(t, parent);
    }
    EditBox* InitEditBox(const char* path, Window* parent)
    {
        EditBox* e = new EditBox(path ? path : "edit");
        XmlInit::InitEditBox(xml, path ? path : "", 0, e);
        return Attach(e, parent);
    }
    ComboBox* InitComboBox(const char* path, Window* parent)
    {
        ComboBox* c = new ComboBox(path ? path : "combo");
        XmlInit::InitComboBox(xml, path ? path : "", 0, c);
        return Attach(c, parent);
    }
    TrackBar* InitTrackBar(const char* path, Window* parent)
    {
        TrackBar* t = new TrackBar(path ? path : "track");
        XmlInit::InitTrackBar(xml, path ? path : "", 0, t);
        return Attach(t, parent);
    }
    Window* InitKeyBinding(const char* path, Window* parent)
    {
        KeyBinding* w = new KeyBinding();
        Engine* engine = Engine::Current();
        w->InitFromXml(xml, path ? path : "", engine ? &engine->Bindings() : nullptr);
        return Attach(w, parent);
    }
    MMShniaga* InitMMShniaga(const char* path, Window* parent)
    {
        MMShniaga* s = new MMShniaga();
        MenuGameState state;
        if (Engine* engine = Engine::Current())
        {
            state.levelLoaded = !engine->LevelName().empty();
            s->isBinded = [engine](const std::string& action, int dik) { return engine->Bindings().IsBinded(action, dik); };
        }
        s->InitShniaga(xml, path ? path : "shniaga_wnd", state);
        return Attach(s, parent);
    }
    void InitAutoStaticGroup(const char* path, Window* w)
    {
        if (w)
            XmlInit::InitAutoStaticGroup(xml, path ? path : "", 0, w);
    }

private:
    XmlReader xml;
};

// --- Static helpers for the exports ------------------------------------------------------------

/**
 * Takes a window the scripts hand over (AttachChild, AddWindow, ...): if Lua owns it (it was made
 * from a script), ownership passes to the C++ parent, as luabind's adopt policy does; a window the
 * engine made (CScriptXmlInit's) is simply attached. Returns the window, or null.
 */
template <class T>
T* Adopt(const luabind::object& child)
{
    if (!child.is_valid() || luabind::type(child) != LUA_TUSERDATA)
        return nullptr;
    T* ptr = luabind::object_cast_nothrow<T*>(child, static_cast<T*>(nullptr));
    if (!ptr)
        return nullptr;
    lua_State* L = child.interpreter();
    child.push(L);
    if (luabind::detail::object_rep* rep = luabind::detail::get_instance(L, -1))
    {
        try
        {
            rep->release();
            // A script-derived window keeps its Lua side alive while the C++ side owns it.
            luabind::detail::adjust_backref_ownership(static_cast<Window*>(ptr), std::true_type());
        }
        catch (const std::exception&)
        {
            // Not Lua's to give: the engine owns it already.
        }
    }
    lua_pop(L, 1);
    return ptr;
}

void WindowInit4(Window* self, float x, float y, float w, float h) { self->SetWndRect(Rect(x, y, x + w, y + h)); }
void WindowInitRect(Window* self, const Frect& r) { self->SetWndRect(FromFrect(r)); }
Frect WindowGetWndRect(Window* self) { return ToFrect(self->GetWndRect()); }
void WindowSetWndRect(Window* self, const Frect& r) { self->SetWndRect(FromFrect(r)); }
void WindowSetWndRect4(Window* self, float x, float y, float w, float h) { self->SetWndRect(Rect(x, y, x + w, y + h)); }
Fvector2 WindowGetWndPos(Window* self) { return ToFvector2(self->GetWndPos()); }
void WindowSetWndPos(Window* self, const Fvector2& p) { self->SetWndPos(Vec2(p.x, p.y)); }
void WindowSetWndPos2(Window* self, float x, float y) { self->SetWndPos(Vec2(x, y)); }
Fvector2 WindowGetWndSize(Window* self) { return ToFvector2(self->GetWndSize()); }
void WindowSetWndSize(Window* self, const Fvector2& s) { self->SetWndSize(Vec2(s.x, s.y)); }
void WindowSetWndSize2(Window* self, float w, float h) { self->SetWndSize(Vec2(w, h)); }
Frect WindowGetAbsoluteRect(Window* self) { return ToFrect(self->GetAbsoluteRect()); }
const char* WindowName(Window* self) { return self->WindowName().c_str(); }
void WindowSetWindowName(Window* self, const char* name) { self->SetWindowName(name ? name : ""); }
void WindowSetFont(Window* self, Font* font)
{
    if (Static* s = dynamic_cast<Static*>(self))
        s->SetFont(font);
}
Font* WindowGetFont(Window* self)
{
    Static* s = dynamic_cast<Static*>(self);
    return s ? FontPtr(s->GetFont()) : nullptr;
}
float WindowMouseX(Window* self) { return self->GetCursorPos().x; }
float WindowMouseY(Window* self) { return self->GetCursorPos().y; }
void WindowAttachChild(Window* self, const luabind::object& child) { self->AttachChild(Adopt<Window>(child)); }
void WindowDetachChild(Window* self, Window* child) { self->DetachChild(child); }

const char* StaticGetText(Static* self)
{
    static thread_local std::string kept;
    kept = self->GetText();
    return kept.c_str();
}
void StaticSetText(Static* self, const char* text) { self->SetText(text ? text : ""); }
void StaticSetTextST(Static* self, const char* id) { self->SetTextST(id ? id : ""); }
void StaticInitTexture(Static* self, const char* name) { self->InitTexture(name ? name : ""); }
void StaticInitTextureEx(Static* self, const char* name, const char* shader) { self->InitTextureEx(name ? name : "", shader ? shader : "hud\\default"); }
Frect StaticGetTextureRect(Static* self) { return ToFrect(self->GetTextureRect()); }
void StaticSetTextureRect(Static* self, const Frect& r) { self->SetTextureRect(FromFrect(r)); }
void StaticSetTextAlign(Static* self, int a) { self->SetTextAlignment(ToTextAlign(a)); }
void StaticSetVTextAlign(Static* self, int a) { self->SetVTextAlignment(ToVTextAlign(a)); }
void StaticSetTextX(Static* self, float x) { self->SetTextOffset(x, self->TextItemControl()->GetTextOffset().y); }
void StaticSetTextY(Static* self, float y) { self->SetTextOffset(self->TextItemControl()->GetTextOffset().x, y); }
float StaticGetTextX(Static* self) { return self->TextItemControl()->GetTextOffset().x; }
float StaticGetTextY(Static* self) { return self->TextItemControl()->GetTextOffset().y; }
void StaticSetFont(Static* self, Font* f) { self->SetFont(f); }
Font* StaticGetFont(Static* self) { return FontPtr(self->GetFont()); }
void StaticSetColor(Static* self, uint32_t c) { self->SetTextureColor(c); }
uint32_t StaticGetColor(Static* self) { return self->GetTextureColor(); }
void StaticSetHeading(Static* self, float h) { self->SetHeading(h); }
float StaticGetHeading(Static*) { return 0.0f; }

const char* LinesGetText(TextLines* self) { return self->GetText().c_str(); }
void LinesSetText(TextLines* self, const char* text) { self->SetText(text ? text : ""); }
void LinesSetTextST(TextLines* self, const char* id) { self->SetText(HasUI() ? UI().strings.Translate(id ? id : "") : (id ? id : "")); }
void LinesSetFont(TextLines* self, Font* f) { self->SetFont(f); }

void Button3tInitTexture(Button3t* self, const char* name) { self->InitTexture(name ? name : ""); }

void TabAddItem(TabControl* self, const luabind::object& child)
{
    if (Button3t* button = Adopt<Button3t>(child))
        self->AddItem(button, button->WindowName());
}
const char* TabGetActiveId(TabControl* self) { return self->GetActiveId().c_str(); }
void TabSetActiveTab(TabControl* self, const char* id) { self->SetActiveTab(id ? id : ""); }
Button3t* TabGetButtonById(TabControl* self, const char* id) { return self->GetButtonById(id ? id : ""); }
Button3t* TabGetButtonByIndex(TabControl* self, int index)
{
    int i = 0;
    for (Window* c : self->GetChildWndList())
        if (Button3t* b = dynamic_cast<Button3t*>(c))
            if (i++ == index)
                return b;
    return nullptr;
}

ListBoxItem* ListBoxAddTextItem(ListBox* self, const char* text) { return self->AddTextItem(text ? text : ""); }
void ListBoxAddExisting(ListBox* self, const luabind::object& child)
{
    if (ListBoxItem* item = Adopt<ListBoxItem>(child))
        self->AddExistingItem(item);
}
Window* ListBoxGetItem(ListBox* self, int index) { return self->GetItemByIndex(index); }
ListBoxItem* ListBoxGetItemByIndex(ListBox* self, int index) { return self->GetItemByIndex(index); }
std::size_t ListBoxGetSize(ListBox* self) { return self->GetSize(); }
void ListBoxSetItemHeight(ListBox* self, float h) { self->itemHeight = h; }
float ListBoxGetItemHeight(ListBox* self) { return self->itemHeight; }
void ListBoxRemoveItem(ListBox* self, ListBoxItem* item) { self->RemoveItem(item); }

Static* ListItemAddTextField(ListBoxItem* self, const char* text, float width) { return self->AddTextField(text ? text : "", width); }
void ListItemSetTextColor(ListBoxItem* self, uint32_t c) { self->SetTextColor(c); }

void ScrollAddWindow(ScrollView* self, const luabind::object& child, bool autoDelete)
{
    if (Window* w = Adopt<Window>(child))
        self->AddWindow(w, autoDelete);
}
int ScrollGetMinScrollPos(ScrollView*) { return 0; }
int ScrollGetMaxScrollPos(ScrollView* self) { return static_cast<int>(self->GetPadSize().y); }
void ScrollSetFixedScrollBar(ScrollView* self, bool b) { self->fixedScrollBar = b; }

const char* EditGetText(EditBox* self)
{
    static thread_local std::string kept;
    kept = self->GetText();
    return kept.c_str();
}
void EditSetText(EditBox* self, const char* t) { self->SetText(t ? t : ""); }
void EditCaptureFocus(EditBox* self, bool b) { self->CaptureFocus(b); }
void EditInitTexture(EditBox* self, const char* name) { self->InitTexture(name ? name : ""); }

ListBoxItem* ComboAddItem(ComboBox* self, const char* text, int tag) { return self->AddItem(text ? text : "", tag); }
void ComboSetListLength(ComboBox* self, int n) { self->listLength = n; }
const char* ComboGetText(ComboBox* self)
{
    static thread_local std::string kept;
    kept = self->GetText();
    return kept.c_str();
}
const char* ComboGetTextOf(ComboBox* self, int index)
{
    (void)self;
    (void)index;
    return "";
}
void ComboSetCurrentID(ComboBox* self, int tag) { self->SetItemToken(tag); }
void ComboSetCurrentIdx(ComboBox* self, int index) { self->SetItemIDX(index); }
void ComboSetCurrentValue(ComboBox* self) { self->SetCurrentOptValue(); }
void ComboSetText(ComboBox* self, const char* text)
{
    (void)self;
    (void)text;
}
void ComboSetVertScroll(ComboBox*, bool) {}

void TrackSetCurrentValue(TrackBar* self) { self->SetCurrentOptValue(); }
bool TrackGetCheck(TrackBar* self) { return self->GetIValue() != 0; }
void TrackSetCheck(TrackBar* self, bool b) { self->SetIValue(b ? 1 : 0); }

void FrameSetColor(FrameWindow* self, uint32_t c) { self->SetTextureColor(c); }
Static* FrameGetTitle(FrameWindow* self) { return dynamic_cast<Static*>(self->FindChild("title")); }
void FrameInit(FrameWindow* self, const char* texture, float x, float y, float w, float h)
{
    self->SetWndRect(Rect(x, y, x + w, y + h));
    self->InitTexture(texture ? texture : "");
}
void FrameLineSetColor(FrameLine* self, uint32_t c) { self->SetTextureColor(c); }
void FrameLineSetOrientation(FrameLine* self, bool vertical) { self->SetVertical(vertical); }
void FrameLineInit(FrameLine* self, const char* texture, float x, float y, float w, float h, bool horizontal)
{
    self->SetWndRect(Rect(x, y, x + w, y + h));
    self->SetVertical(!horizontal);
    self->InitTexture(texture ? texture : "");
}

void MessageBoxExInit(MessageBoxEx* self, const char* templ) { self->InitMessageBox(templ ? templ : ""); }
void MessageBoxExSetText(MessageBoxEx* self, const char* text) { self->SetText(text ? text : ""); }
const char* MessageBoxExGetHost(MessageBoxEx* self)
{
    static thread_local std::string kept;
    kept = self->GetHost();
    return kept.c_str();
}
const char* MessageBoxExGetPassword(MessageBoxEx* self)
{
    static thread_local std::string kept;
    kept = self->GetPassword();
    return kept.c_str();
}

void ScriptWndRegister1(ScriptWnd* self, Window* w) { self->Register(w); }
void ScriptWndRegister2(ScriptWnd* self, Window* w, const char* name) { self->Register(w, name ? name : ""); }
bool ScriptWndLoad(ScriptWnd* self, const char* file) { return self->Load(file ? file : ""); }
template <class T>
T* ScriptWndGet(ScriptWnd* self, const char* name)
{
    return name ? dynamic_cast<T*>(self->FindChild(name)) : nullptr;
}

void ShniagaSetPage(MMShniaga* self, int page, const char* file, const char* path)
{
    self->SetPage(static_cast<MMShniaga::PageId>(page), file ? file : "", path ? path : "");
}
void ShniagaShowPage(MMShniaga* self, int page) { self->ShowPage(static_cast<MMShniaga::PageId>(page)); }

// --- The main menu as the scripts see it (CMainMenu) ------------------------------------------

struct LoginManager
{
    luabind::object get_current_profile() const { return luabind::object(); }
    void logout() {}
    const char* get_nick_from_registry() const { return ""; }
    bool get_remember_me_from_registry() const { return false; }
};
struct AccountManager
{
};
struct ProfileStore
{
};
struct PatchProgress
{
    bool GetInProgress() const { return false; }
    float GetProgress() const { return 0.0f; }
    const char* GetStatus() const { return ""; }
    const char* GetFlieName() const { return ""; }
};

class ScriptMainMenu
{
public:
    explicit ScriptMainMenu(Engine& inEngine) : engine(inEngine) {}
    const char* GetGSVer() const { return engine.MainMenu().version.c_str(); }
    const char* GetPlayerName() const { return "Player"; }
    const char* GetCDKey() const { return ""; }
    LoginManager* GetLoginMngr() { return &login; }
    AccountManager* GetAccountMngr() { return &account; }
    ProfileStore* GetProfileStore() { return &store; }
    PatchProgress* GetPatchProgress() { return &patch; }
    void CancelDownload() {}
    bool IsActive() const { return engine.IsMainMenuActive(); }

private:
    Engine& engine;
    LoginManager login;
    AccountManager account;
    ProfileStore store;
    PatchProgress patch;
};

// COptionsManager: the option controls by group (UI().options), on the engine's console variables.
struct OptionsManager
{
    static ui::OptionsManager* Get()
    {
        Engine* engine = Engine::Current();
        return engine ? &engine->UiContext().options : nullptr;
    }
    void SaveBackupValues(const char* group)
    {
        if (ui::OptionsManager* o = Get())
            o->SaveBackupValues(group ? group : "");
    }
    void SetCurrentValues(const char* group)
    {
        if (ui::OptionsManager* o = Get())
            o->SetCurrentValues(group ? group : "");
    }
    void SaveValues(const char* group)
    {
        if (ui::OptionsManager* o = Get())
            o->SaveValues(group ? group : "");
    }
    void UndoGroup(const char* group)
    {
        if (ui::OptionsManager* o = Get())
            o->UndoGroup(group ? group : "");
    }
    void OptionsPostAccept()
    {
        if (ui::OptionsManager* o = Get())
            o->OptionsPostAccept();
    }
    void SendMessage2Group(const char* group, const char* message)
    {
        if (ui::OptionsManager* o = Get())
            o->SendMessage2Group(group ? group : "", message ? message : "");
    }
    bool NeedSystemRestart() const
    {
        const ui::OptionsManager* o = Get();
        return o && o->NeedSystemRestart();
    }
    bool NeedVidRestart() const
    {
        const ui::OptionsManager* o = Get();
        return o && o->NeedVidRestart();
    }
    bool IsGroupChanged(const char* group) const
    {
        const ui::OptionsManager* o = Get();
        return o && o->IsGroupChanged(group ? group : "");
    }
};

struct UiEvents
{
};
struct DikKeys
{
};
struct KeyBindingsTable
{
};

ScriptMainMenu* GetMainMenu(lua_State* L)
{
    Engine* engine = Engine::Get(L);
    if (!engine)
        return nullptr;
    std::shared_ptr<void>& kept = engine->Singleton("main_menu");
    if (!kept)
        kept = std::make_shared<ScriptMainMenu>(*engine);
    return static_cast<ScriptMainMenu*>(kept.get());
}

int DikToBind(lua_State* L, int dik)
{
    Engine* engine = Engine::Get(L);
    if (!engine)
        return -1;
    return KeyBindings::ActionId(engine->Bindings().ActionOfKey(dik));
}

int BindToDik(lua_State* L, int action)
{
    Engine* engine = Engine::Get(L);
    if (!engine)
        return 0;
    return engine->Bindings().KeyOfAction(KeyBindings::ActionName(action));
}

Font* GetFontByName(const char* name)
{
    return HasUI() ? FontPtr(UI().fonts.Get(name)) : nullptr;
}

// CUITextureMaster's script side in Shadow of Chernobyl (TEX_INFO, GetTextureInfo, GetTextureName,
// GetTextureRect): a texture description's file and its rectangle (texels; x2, y2 the right and
// bottom edges).
struct ScriptTexInfo
{
    std::string file;
    Frect rect;
    const char* get_file_name() const { return file.c_str(); }
    Frect get_rect() const { return rect; }
};

const TextureInfo* FindTextureInfo(lua_State* L, const char* name)
{
    Engine* engine = Engine::Get(L);
    return engine && name ? engine->UiContext().textures.Find(name) : nullptr;
}

// CUITextureMaster::FindItem: the id's entry, else the default's (X-Ray asserts when neither is there).
ScriptTexInfo GetTextureInfo(lua_State* L, const char* name, const char* defaultName)
{
    const TextureInfo* info = FindTextureInfo(L, name);
    if (!info)
        info = FindTextureInfo(L, defaultName);
    ScriptTexInfo out;
    if (info)
    {
        out.file = info->file;
        out.rect = ToFrect(info->rect);
    }
    else if (Engine* engine = Engine::Get(L))
    {
        engine->Log(LogLevel::Warning, std::string("GetTextureInfo: no texture description ") + (name ? name : "") + " or " + (defaultName ? defaultName : ""));
        out.file = name ? name : "";
    }
    return out;
}

// GetTextureFileName: the id's file, else the name itself (a texture file).
const char* GetTextureName(lua_State* L, const char* name)
{
    const TextureInfo* info = FindTextureInfo(L, name);
    Engine* engine = Engine::Get(L);
    return info && engine ? engine->Keep(info->file) : (name ? name : "");
}

Frect GetTextureRectOf(lua_State* L, const char* name)
{
    const TextureInfo* info = FindTextureInfo(L, name);
    return info ? ToFrect(info->rect) : Frect().set(0.0f, 0.0f, 0.0f, 0.0f);
}
} // namespace

void ExportUi(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();

    module(L)
    [
        class_<Font>("CGameFont")
            .enum_("EAligment")[value("alLeft", 0), value("alRight", 1), value("alCenter", 2)],
        class_<ScriptTexInfo>("TEX_INFO")
            .def("get_file_name", &ScriptTexInfo::get_file_name)
            .def("get_rect", &ScriptTexInfo::get_rect),
        def("GetTextureInfo", &GetTextureInfo),
        def("GetTextureName", &GetTextureName),
        def("GetTextureRect", &GetTextureRectOf),
        def("GetFontSmall", +[]() { return GetFontByName("small"); }),
        def("GetFontMedium", +[]() { return GetFontByName("medium"); }),
        def("GetFontDI", +[]() { return GetFontByName("di"); }),
        def("GetFontGraffiti19Russian", +[]() { return GetFontByName("graffiti19"); }),
        def("GetFontGraffiti22Russian", +[]() { return GetFontByName("graffiti22"); }),
        def("GetFontLetterica16Russian", +[]() { return GetFontByName("letterica16"); }),
        def("GetFontLetterica18Russian", +[]() { return GetFontByName("letterica18"); }),
        def("GetFontGraffiti32Russian", +[]() { return GetFontByName("graffiti32"); }),
        def("GetFontGraffiti50Russian", +[]() { return GetFontByName("graffiti50"); }),
        def("GetFontLetterica25", +[]() { return GetFontByName("letterica25"); }),
        def("GetARGB", +[](unsigned a, unsigned r, unsigned g, unsigned b) -> uint32_t { return ColorArgb(a & 0xFF, r & 0xFF, g & 0xFF, b & 0xFF); }),
        def("GetCursorPosition", +[]() { return HasUI() ? ToFvector2(UI().cursor) : Fvector2(); }),
        def("SetCursorPosition", +[](const Fvector2& p) {
            if (HasUI())
                UI().cursor.set(p.x, p.y);
        }),

        class_<Window, no_bases, default_holder, WindowWrapper>("CUIWindow")
            .def(constructor<>())
            .def("AttachChild", &WindowAttachChild)
            .def("DetachChild", &WindowDetachChild)
            .def("SetAutoDelete", &Window::SetAutoDelete)
            .def("IsAutoDelete", &Window::IsAutoDelete)
            .def("IsCursorOverWindow", &Window::CursorOverWindow)
            .def("GetAbsoluteRect", &WindowGetAbsoluteRect)
            .def("Init", &WindowInit4)
            .def("Init", &WindowInitRect)
            .def("GetWndRect", &WindowGetWndRect)
            .def("SetWndRect", &WindowSetWndRect)
            .def("SetWndRect", &WindowSetWndRect4)
            .def("GetWndPos", &WindowGetWndPos)
            .def("SetWndPos", &WindowSetWndPos)
            .def("SetWndPos", &WindowSetWndPos2)
            .def("GetWndSize", &WindowGetWndSize)
            .def("SetWndSize", &WindowSetWndSize)
            .def("SetWndSize", &WindowSetWndSize2)
            .def("GetWidth", &Window::GetWidth)
            .def("SetWidth", &Window::SetWidth)
            .def("GetHeight", &Window::GetHeight)
            .def("SetHeight", &Window::SetHeight)
            .def("Enable", &Window::Enable)
            .def("IsEnabled", &Window::IsEnabled)
            .def("Show", &Window::Show)
            .def("IsShown", &Window::IsShown)
            .def("SetFont", &WindowSetFont)
            .def("GetFont", &WindowGetFont)
            .def("GetMouseX", &WindowMouseX)
            .def("GetMouseY", &WindowMouseY)
            .def("WindowName", &WindowName)
            .def("SetWindowName", &WindowSetWindowName),

        class_<TextLines>("CUILines")
            .def("SetFont", &LinesSetFont)
            .def("SetText", &LinesSetText)
            .def("SetTextST", &LinesSetTextST)
            .def("GetText", &LinesGetText)
            .def("SetElipsis", &TextLines::SetEllipsis)
            .def("SetEllipsis", &TextLines::SetEllipsis)
            .def("SetTextColor", &TextLines::SetTextColor),

        class_<Static, Window>("CUIStatic")
            .def(constructor<>())
            .def("TextControl", &Static::TextItemControl)
            .def("SetText", &StaticSetText)
            .def("SetTextST", &StaticSetTextST)
            .def("GetText", &StaticGetText)
            .def("SetTextOffset", &Static::SetTextOffset)
            .def("SetTextX", &StaticSetTextX)
            .def("SetTextY", &StaticSetTextY)
            .def("GetTextX", &StaticGetTextX)
            .def("GetTextY", &StaticGetTextY)
            .def("SetColor", &StaticSetColor)
            .def("GetColor", &StaticGetColor)
            .def("SetFont", &StaticSetFont)
            .def("GetFont", &StaticGetFont)
            .def("SetTextColor", &Static::SetTextColor)
            .def("GetTextColor", &Static::GetTextColor)
            .def("SetTextComplexMode", &Static::SetTextComplexMode)
            .def("SetTextAlignment", &StaticSetTextAlign)
            .def("SetTextAlign", &StaticSetTextAlign)
            .def("SetVTextAlignment", &StaticSetVTextAlign)
            .def("AdjustHeightToText", &Static::AdjustHeightToText)
            .def("AdjustWidthToText", &Static::AdjustWidthToText)
            .def("InitTexture", &StaticInitTexture)
            .def("InitTextureEx", &StaticInitTextureEx)
            .def("SetTextureColor", &Static::SetTextureColor)
            .def("GetTextureColor", &Static::GetTextureColor)
            .def("SetTextureOffset", &Static::SetTextureOffset)
            .def("SetTextureRect", &StaticSetTextureRect)
            .def("GetTextureRect", &StaticGetTextureRect)
            .def("SetOriginalRect", &StaticSetTextureRect)
            .def("GetOriginalRect", &StaticGetTextureRect)
            .def("SetStretchTexture", &Static::SetStretchTexture)
            .def("GetStretchTexture", &Static::GetStretchTexture)
            .def("SetHeading", &StaticSetHeading)
            .def("GetHeading", &StaticGetHeading)
            .def("SetEllipsis", &Static::SetEllipsis)
            .def("SetElipsis", &Static::SetEllipsis)
            .def("ClipperOn", +[](Static*) {})
            .def("ClipperOff", +[](Static*) {}),

        class_<Button, Static>("CUIButton")
            .def(constructor<>()),

        class_<Button3t, Button>("CUI3tButton")
            .def(constructor<>())
            .def("InitTexture", &Button3tInitTexture),

        class_<CheckButton, Button3t>("CUICheckButton")
            .def(constructor<>())
            .def("GetCheck", &CheckButton::GetCheck)
            .def("SetCheck", &CheckButton::SetCheck)
            .def("SetDependControl", &CheckButton::SetDependControl),

        class_<TabControl, Window>("CUITabControl")
            .def(constructor<>())
            .def("AddItem", &TabAddItem)
            .def("GetActiveId", &TabGetActiveId)
            .def("GetActiveIndex", &TabControl::GetActiveIndex)
            .def("GetTabsCount", &TabControl::GetTabsCount)
            .def("SetActiveTab", &TabSetActiveTab)
            .def("SetNewActiveTab", &TabControl::SetActiveTabByIndex)
            .def("GetButtonById", &TabGetButtonById)
            .def("GetButtonByIndex", &TabGetButtonByIndex),

        class_<ScrollView, Window>("CUIScrollView")
            .def(constructor<>())
            .def("AddWindow", &ScrollAddWindow)
            .def("RemoveWindow", &ScrollView::RemoveWindow)
            .def("Clear", &ScrollView::Clear)
            .def("ScrollToBegin", &ScrollView::ScrollToBegin)
            .def("ScrollToEnd", &ScrollView::ScrollToEnd)
            .def("GetMinScrollPos", &ScrollGetMinScrollPos)
            .def("GetMaxScrollPos", &ScrollGetMaxScrollPos)
            .def("GetCurrentScrollPos", &ScrollView::GetCurrentScrollPos)
            .def("SetFixedScrollBar", &ScrollSetFixedScrollBar)
            .def("SetScrollPos", &ScrollView::SetCurrentScrollPos),

        class_<ListBoxItem, Button3t, default_holder, ListBoxItemWrapper>("CUIListBoxItem")
            .def(constructor<float>())
            .def("GetTextItem", &ListBoxItem::GetTextItem)
            .def("AddTextField", &ListItemAddTextField)
            .def("SetTextColor", &ListItemSetTextColor),

        class_<ListBox, ScrollView>("CUIListBox")
            .def(constructor<>())
            .def("ShowSelectedItem", &ListBox::ShowSelectedItem)
            .def("RemoveAll", &ListBox::RemoveAll)
            .def("GetSize", &ListBoxGetSize)
            .def("GetSelectedItem", &ListBox::GetSelectedItem)
            .def("GetSelectedIndex", &ListBox::GetSelectedIndex)
            .def("SetSelectedIndex", &ListBox::SetSelectedIndex)
            .def("SetItemHeight", &ListBoxSetItemHeight)
            .def("GetItemHeight", &ListBoxGetItemHeight)
            .def("GetItemByIndex", &ListBoxGetItemByIndex)
            .def("GetItem", &ListBoxGetItem)
            .def("RemoveItem", &ListBoxRemoveItem)
            .def("AddTextItem", &ListBoxAddTextItem)
            .def("AddExistingItem", &ListBoxAddExisting),

        class_<FrameWindow, Window>("CUIFrameWindow")
            .def(constructor<>())
            .def("SetWidth", &FrameWindow::SetWidth)
            .def("SetHeight", &FrameWindow::SetHeight)
            .def("SetColor", &FrameSetColor)
            .def("GetTitleStatic", &FrameGetTitle)
            .def("Init", &FrameInit),

        class_<FrameLine, Window>("CUIFrameLineWnd")
            .def(constructor<>())
            .def("SetWidth", &FrameLine::SetWidth)
            .def("SetHeight", &FrameLine::SetHeight)
            .def("SetColor", &FrameLineSetColor)
            .def("SetOrientation", &FrameLineSetOrientation)
            .def("GetTitleStatic", &FrameLine::Title)
            .def("Init", &FrameLineInit),

        class_<EditBox, FrameLine>("CUIEditBox")
            .def(constructor<>())
            .def("SetText", &EditSetText)
            .def("GetText", &EditGetText)
            .def("CaptureFocus", &EditCaptureFocus)
            .def("InitTexture", &EditInitTexture),

        class_<ComboBox, Window>("CUIComboBox")
            .def(constructor<>())
            .def("SetVertScroll", &ComboSetVertScroll)
            .def("SetListLength", &ComboSetListLength)
            .def("CurrentID", &ComboBox::CurrentID)
            .def("SetCurrentID", &ComboSetCurrentID)
            .def("disable_id", &ComboBox::DisableId)
            .def("enable_id", &ComboBox::EnableId)
            .def("AddItem", &ComboAddItem)
            .def("GetText", &ComboGetText)
            .def("GetTextOf", &ComboGetTextOf)
            .def("SetText", &ComboSetText)
            .def("ClearList", &ComboBox::ClearList)
            .def("SetCurrentValue", &ComboSetCurrentValue)
            .def("SetCurrentOptValue", &ComboSetCurrentValue)
            .def("SetCurrentIdx", &ComboSetCurrentIdx)
            .def("GetCurrentIdx", &ComboBox::CurrentID),

        class_<TrackBar, FrameLine>("CUITrackBar")
            .def(constructor<>())
            .def("GetCheck", &TrackGetCheck)
            .def("SetCheck", &TrackSetCheck)
            .def("GetIValue", &TrackBar::GetIValue)
            .def("GetFValue", &TrackBar::GetFValue)
            .def("SetOptIBounds", &TrackBar::SetOptIBounds)
            .def("SetOptFBounds", &TrackBar::SetOptFBounds)
            .def("SetCurrentValue", &TrackSetCurrentValue),

        class_<ProgressBar, Window>("CUIProgressBar")
            .def(constructor<>())
            .def("SetProgressPos", &ProgressBar::SetProgressPos)
            .def("GetProgressPos", &ProgressBar::GetProgressPos)
            .def("GetRange_min", &ProgressBar::GetRange_min)
            .def("GetRange_max", &ProgressBar::GetRange_max),

        class_<DialogWnd, Window>("CUIDialogWnd")
            .def("ShowDialog", &DialogWnd::ShowDialog)
            .def("HideDialog", &DialogWnd::HideDialog)
            .def("GetHolder", &DialogWnd::GetHolder)
            .def("SetHolder", &DialogWnd::SetHolder),

        class_<DialogHolder>("CDialogHolder")
            // CDialogHolder::StartStopMenu, the older games' name for showing and hiding a dialog.
            .def("start_stop_menu", +[](DialogHolder* self, DialogWnd* dialog, bool hideIndicators) {
                if (!dialog)
                    return;
                if (dialog->IsShown())
                    self->StopDialog(dialog);
                else
                    self->StartDialog(dialog, hideIndicators);
            }),

        // The HUD's messages (SDrawStaticStruct) and the game's UI as get_hud() gives it (CUIGameCustom).
        class_<CustomStatic>("SDrawStaticStruct")
            .def_readwrite("m_endTime", &CustomStatic::endTime)
            .def("wnd", &CustomStatic::Wnd),

        class_<GameUi, DialogHolder>("CUIGameCustom")
            // Through wrappers: a script passing nil for the id must not reach the library as a null string.
            .def("AddCustomStatic", +[](GameUi* self, const char* id, bool singleInstance) -> CustomStatic* {
                return id ? self->AddCustomStatic(id, singleInstance) : nullptr;
            })
            .def("GetCustomStatic", +[](GameUi* self, const char* id) -> CustomStatic* { return id ? self->GetCustomStatic(id) : nullptr; })
            .def("RemoveCustomStatic", +[](GameUi* self, const char* id) {
                if (id)
                    self->RemoveCustomStatic(id);
            })
            .def("HideActorMenu", +[](GameUi* game) { game->ShowInventory(false); })
            .def("HidePdaMenu", +[](GameUi* game) { game->ShowPda(false); }),

        def("get_hud", +[](lua_State* state) -> GameUi* {
            Engine* e = Engine::Get(state);
            return e ? &e->GameUi() : nullptr;
        }),

        class_<MessageBoxEx, DialogWnd>("CUIMessageBoxEx")
            .def(constructor<>())
            .def("Init", &MessageBoxExInit)
            .def("InitMessageBox", &MessageBoxExInit)
            .def("SetText", &MessageBoxExSetText)
            .def("GetHost", &MessageBoxExGetHost)
            .def("GetPassword", &MessageBoxExGetPassword),

        class_<ScriptWnd, DialogWnd, default_holder, ScriptWndWrapper>("CUIScriptWnd")
            .def(constructor<>())
            .def("AddCallback", &ScriptWndAddCallback)
            .def("AddCallback", &ScriptWndAddCallback3)
            .def("Register", &ScriptWndRegister1)
            .def("Register", &ScriptWndRegister2)
            .def("Load", &ScriptWndLoad)
            .def("OnKeyboard", &ScriptWnd::OnKeyboardAction, &ScriptWndWrapper::OnKeyboard_static)
            .def("Update", &ScriptWnd::Update, &ScriptWndWrapper::Update_static)
            .def("Dispatch", &ScriptWnd::Dispatch, &ScriptWndWrapper::Dispatch_static)
            .def("NeedCursor", &ScriptWnd::NeedCursor, &ScriptWndWrapper::NeedCursor_static)
            .def("GetButton", &ScriptWndGet<Button>)
            .def("GetMessageBox", &ScriptWndGet<MessageBoxEx>)
            .def("GetCheckButton", &ScriptWndGet<CheckButton>)
            .def("GetStatic", &ScriptWndGet<Static>)
            .def("GetEditBox", &ScriptWndGet<EditBox>)
            .def("GetDialogWnd", &ScriptWndGet<DialogWnd>)
            .def("GetFrameWindow", &ScriptWndGet<FrameWindow>)
            .def("GetFrameLineWnd", &ScriptWndGet<FrameLine>)
            .def("GetProgressBar", &ScriptWndGet<ProgressBar>)
            .def("GetTabControl", &ScriptWndGet<TabControl>)
            .def("GetListBox", &ScriptWndGet<ListBox>),

        class_<MMShniaga, Window>("CUIMMShniaga")
            .enum_("enum_page_id")[value("epi_main", 0), value("epi_new_game", 1), value("epi_new_network_game", 2)]
            .def("SetVisibleMagnifier", &MMShniaga::SetVisibleMagnifier)
            .def("SetPage", &ShniagaSetPage)
            .def("ShowPage", &ShniagaShowPage),

        class_<ScriptXmlInit>("CScriptXmlInit")
            .def(constructor<>())
            .def("ParseFile", &ScriptXmlInit::ParseFile)
            .def("ParseShTexInfo", &ScriptXmlInit::ParseShTexInfo)
            .def("InitWindow", &ScriptXmlInit::InitWindow)
            .def("InitStatic", &ScriptXmlInit::InitStatic)
            .def("InitTextWnd", &ScriptXmlInit::InitTextWnd)
            .def("InitLabel", &ScriptXmlInit::InitStatic)
            .def("InitButton", &ScriptXmlInit::InitButton)
            .def("Init3tButton", &ScriptXmlInit::Init3tButton)
            .def("InitCheck", &ScriptXmlInit::InitCheck)
            .def("InitFrame", &ScriptXmlInit::InitFrame)
            .def("InitFrameLine", &ScriptXmlInit::InitFrameLine)
            .def("InitProgressBar", &ScriptXmlInit::InitProgressBar)
            .def("InitScrollView", &ScriptXmlInit::InitScrollView)
            .def("InitListBox", &ScriptXmlInit::InitListBox)
            .def("InitTab", &ScriptXmlInit::InitTab)
            .def("InitEditBox", &ScriptXmlInit::InitEditBox)
            .def("InitComboBox", &ScriptXmlInit::InitComboBox)
            .def("InitTrackBar", &ScriptXmlInit::InitTrackBar)
            .def("InitKeyBinding", &ScriptXmlInit::InitKeyBinding)
            .def("InitMMShniaga", &ScriptXmlInit::InitMMShniaga)
            .def("InitAutoStaticGroup", &ScriptXmlInit::InitAutoStaticGroup),

        class_<UiEvents>("ui_events")
            .enum_("events")
            [
                value("WINDOW_LBUTTON_DOWN", WINDOW_LBUTTON_DOWN),
                value("WINDOW_RBUTTON_DOWN", WINDOW_RBUTTON_DOWN),
                value("WINDOW_LBUTTON_UP", WINDOW_LBUTTON_UP),
                value("WINDOW_RBUTTON_UP", WINDOW_RBUTTON_UP),
                value("WINDOW_MOUSE_MOVE", WINDOW_MOUSE_MOVE),
                value("WINDOW_LBUTTON_DB_CLICK", WINDOW_LBUTTON_DB_CLICK),
                value("WINDOW_KEY_PRESSED", WINDOW_KEY_PRESSED),
                value("WINDOW_KEY_RELEASED", WINDOW_KEY_RELEASED),
                value("WINDOW_MOUSE_CAPTURE_LOST", WINDOW_MOUSE_CAPTURE_LOST),
                value("WINDOW_KEYBOARD_CAPTURE_LOST", WINDOW_KEYBOARD_CAPTURE_LOST),
                value("STATIC_FOCUS_RECEIVED", WINDOW_FOCUS_RECEIVED),
                value("STATIC_FOCUS_LOST", WINDOW_FOCUS_LOST),
                value("BUTTON_CLICKED", BUTTON_CLICKED),
                value("BUTTON_DOWN", BUTTON_DOWN),
                value("TAB_CHANGED", TAB_CHANGED),
                value("CHECK_BUTTON_SET", CHECK_BUTTON_SET),
                value("CHECK_BUTTON_RESET", CHECK_BUTTON_RESET),
                value("RADIOBUTTON_SET", RADIOBUTTON_SET),
                value("SCROLLBOX_MOVE", SCROLLBOX_MOVE),
                value("SCROLLBAR_VSCROLL", SCROLLBAR_VSCROLL),
                value("SCROLLBAR_HSCROLL", SCROLLBAR_HSCROLL),
                value("LIST_ITEM_CLICKED", LIST_ITEM_CLICKED),
                value("LIST_ITEM_SELECT", LIST_ITEM_SELECT),
                value("LIST_ITEM_UNSELECT", LIST_ITEM_UNSELECT),
                value("PROPERTY_CLICKED", PROPERTY_CLICKED),
                value("MESSAGE_BOX_OK_CLICKED", MESSAGE_BOX_OK_CLICKED),
                value("MESSAGE_BOX_YES_CLICKED", MESSAGE_BOX_YES_CLICKED),
                value("MESSAGE_BOX_NO_CLICKED", MESSAGE_BOX_NO_CLICKED),
                value("MESSAGE_BOX_CANCEL_CLICKED", MESSAGE_BOX_CANCEL_CLICKED),
                value("MESSAGE_BOX_COPY_CLICKED", MESSAGE_BOX_COPY_CLICKED),
                value("MESSAGE_BOX_QUIT_GAME_CLICKED", MESSAGE_BOX_QUIT_GAME_CLICKED),
                value("MESSAGE_BOX_QUIT_WIN_CLICKED", MESSAGE_BOX_QUIT_WIN_CLICKED),
                value("EDIT_TEXT_COMMIT", EDIT_TEXT_COMMIT),
                value("MAIN_MENU_RELOADED", MAIN_MENU_RELOADED)
            ],

        class_<ScriptMainMenu>("CMainMenu")
            .def("GetGSVer", &ScriptMainMenu::GetGSVer)
            .def("GetPlayerName", &ScriptMainMenu::GetPlayerName)
            .def("GetCDKey", &ScriptMainMenu::GetCDKey)
            .def("GetLoginMngr", &ScriptMainMenu::GetLoginMngr)
            .def("GetAccountMngr", &ScriptMainMenu::GetAccountMngr)
            .def("GetProfileStore", &ScriptMainMenu::GetProfileStore)
            .def("GetPatchProgress", &ScriptMainMenu::GetPatchProgress)
            .def("CancelDownload", &ScriptMainMenu::CancelDownload)
            .def("IsActive", &ScriptMainMenu::IsActive),
        class_<LoginManager>("login_manager")
            .def("get_current_profile", &LoginManager::get_current_profile)
            .def("logout", &LoginManager::logout)
            .def("get_nick_from_registry", &LoginManager::get_nick_from_registry)
            .def("get_remember_me_from_registry", &LoginManager::get_remember_me_from_registry),
        class_<AccountManager>("account_manager"),
        class_<ProfileStore>("profile_store"),
        class_<PatchProgress>("Patch_Dawnload_Progress")
            .def("GetInProgress", &PatchProgress::GetInProgress)
            .def("GetProgress", &PatchProgress::GetProgress)
            .def("GetStatus", &PatchProgress::GetStatus)
            .def("GetFlieName", &PatchProgress::GetFlieName),
        class_<OptionsManager>("COptionsManager")
            .def(constructor<>())
            .def("SaveBackupValues", &OptionsManager::SaveBackupValues)
            .def("SetCurrentValues", &OptionsManager::SetCurrentValues)
            .def("SaveValues", &OptionsManager::SaveValues)
            .def("UndoGroup", &OptionsManager::UndoGroup)
            .def("OptionsPostAccept", &OptionsManager::OptionsPostAccept)
            .def("SendMessage2Group", &OptionsManager::SendMessage2Group)
            .def("NeedSystemRestart", &OptionsManager::NeedSystemRestart)
            .def("NeedVidRestart", &OptionsManager::NeedVidRestart)
            .def("IsGroupChanged", &OptionsManager::IsGroupChanged),

        def("dik_to_bind", &DikToBind),
        def("bind_to_dik", &BindToDik),
        def("time_global_async", +[](lua_State* state) -> uint32_t {
            Engine* e = Engine::Get(state);
            return e ? e->GetHost().TimeGlobal() : 0;
        }),
        def("is_enough_address_space_available", +[]() { return true; })
    ];

    // level.start_stop_menu(dialog, hide the indicators): the older games' way to put a script
    // dialog over the game or take it off (CUIGame's StartStopMenu): a door's code pad, a sleep box.
    module(L, "level")
    [
        def("start_stop_menu", +[](lua_State* state, DialogWnd* dialog, bool hideIndicators) {
            Engine* e = Engine::Get(state);
            if (!e || !dialog)
                return;
            DialogHolder* current = CurrentDialogHolder();
            if (e->IsGameUiActive() && !e->IsMainMenuActive())
                SetCurrentDialogHolder(&e->GameUi());
            if (dialog->IsShown())
                dialog->HideDialog();
            else
                dialog->ShowDialog(hideIndicators);
            SetCurrentDialogHolder(current);
        })
    ];
    module(L, "main_menu")
    [
        def("get_main_menu", &GetMainMenu)
    ];

    // DIK_keys and key_bindings: every key and action by name.
    {
        class_<DikKeys> dik("DIK_keys");
        for (const auto& [name, code] : AllKeys())
            dik.enum_("keys")[value(engine.Keep(name), code)];
        // The mouse buttons as the scripts' MOUSE_1 .. MOUSE_3.
        dik.enum_("keys")[value("MOUSE_1", 0x100)];
        dik.enum_("keys")[value("MOUSE_2", 0x101)];
        dik.enum_("keys")[value("MOUSE_3", 0x102)];
        class_<KeyBindingsTable> keys("key_bindings");
        for (int id = 0;; ++id)
        {
            const std::string name = KeyBindings::ActionName(id);
            if (name.empty())
                break;
            keys.enum_("bindings")[value(engine.Keep(name), id)];
        }
        module(L)[dik, keys];
    }
}
} // namespace noolith::script
