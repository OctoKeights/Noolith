#include "Compiler.h"

#include "ScriptCore.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"

#include <algorithm>
#include <cctype>
#include <cstdio>
#include <cstdlib>

namespace noolith::script
{
namespace
{
const char* const EngineKey = "noolith.engine";
const char* const GlobalNamespace = "_G";
Engine* CurrentEngine = nullptr;

std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

std::string PopString(lua_State* L)
{
    size_t length = 0;
    const char* text = lua_tolstring(L, -1, &length);
    std::string result = text ? std::string(text, length) : std::string("(error object is not a string)");
    lua_pop(L, 1);
    return result;
}

std::string Describe(lua_State* L, int index)
{
    index = index < 0 ? lua_gettop(L) + index + 1 : index;
    lua_getfield(L, LUA_GLOBALSINDEX, "tostring");
    lua_pushvalue(L, index);
    if (lua_pcall(L, 1, 1, 0) == 0)
    {
        size_t length = 0;
        if (const char* text = lua_tolstring(L, -1, &length))
        {
            std::string result(text, length);
            lua_pop(L, 1);
            return result;
        }
    }
    lua_pop(L, 1);
    // tostring failed (luabind's objects without __tostring): the type and the address, as Lua's own.
    char text[64];
    std::snprintf(text, sizeof text, "%s: %p", luaL_typename(L, index), lua_topointer(L, index));
    return text;
}

std::vector<std::string> Split(const std::string& s, char c)
{
    std::vector<std::string> parts;
    size_t start = 0;
    while (true)
    {
        const size_t at = s.find(c, start);
        parts.push_back(s.substr(start, at == std::string::npos ? std::string::npos : at - start));
        if (at == std::string::npos)
            break;
        start = at + 1;
    }
    return parts;
}

// luabind's memory (X-Ray's luabind_allocator): realloc semantics, size 0 frees.
void* __cdecl LuabindAllocator(void*, const void* pointer, size_t size)
{
    if (size == 0)
    {
        std::free(const_cast<void*>(pointer));
        return nullptr;
    }
    return std::realloc(const_cast<void*>(pointer), size);
}

// X-Ray's luabind callbacks (CScriptEngine::setup_callbacks): errors raised inside luabind calls.
void LuabindPcall(lua_State* L) { lua_pushcfunction(L, &Engine::Traceback); }

// CScriptEngine::lua_panic: an error outside any protected call, after which Lua ends the program.
int Panic(lua_State* L)
{
    if (Engine* engine = Engine::Get(L))
    {
        const char* message = lua_tostring(L, -1);
        engine->Log(LogLevel::Error, std::string("Lua error outside a protected call: ") + (message ? message : "(error object is not a string)"));
    }
    return 0;
}
} // namespace

Engine* Engine::Current() { return CurrentEngine; }

Engine::Engine(Host& inHost, const std::string& inDataDir) : host(inHost), dataDir(inDataDir)
{
    CurrentEngine = this;
    luabind::allocator = &LuabindAllocator;
    luabind::allocator_context = nullptr;
    std::replace(dataDir.begin(), dataDir.end(), '\\', '/');
    if (!dataDir.empty() && dataDir.back() == '/')
        dataDir.pop_back();
    scriptsDir = dataDir + "/scripts";
    configDir = dataDir + "/configs";
    std::string probe;
    if (!host.ReadFile(configDir + "/system.ltx", probe))
        configDir = dataDir + "/config"; // the folder's name in some installs
    for (const std::string& file : host.ListFiles(scriptsDir, "*.script"))
    {
        const size_t dot = file.find_last_of('.');
        scripts[Lower(file.substr(0, dot))] = scriptsDir + "/" + file;
    }
    factory = std::make_unique<ObjectFactory>(*this);

    // The console's variables: the player's saved ones over the defaults; changes go to the host.
    std::string userConfig;
    if (host.ReadUserConfig(userConfig))
        console.LoadText(userConfig);
    gameDifficulty = std::max(0, console.GetTokenId("g_game_difficulty"));
    console.onChanged = [this](const std::string& name) {
        if (name == "g_game_difficulty")
            gameDifficulty = std::max(0, console.GetTokenId(name));
        host.ConsoleVariableChanged(name, console.GetString(name));
    };

    L = luaL_newstate();
    if (!L)
    {
        host.Log(LogLevel::Error, "Can't create the Lua virtual machine.");
        return;
    }
    lua_pushlightuserdata(L, this);
    lua_setfield(L, LUA_REGISTRYINDEX, EngineKey);
    lua_atpanic(L, &Panic);

    // CScriptEngine::init's order: luabind, its callbacks, the engine's exports, then the libraries.
    lj_allow_escape_sequences(0); // openxray.ltx [lua_scripting] allow_escape_sequences = false
    luabind::open(L);
    luabind::disable_super_deprecation();
    luabind::bind_class_info(L);
    luabind::set_pcall_callback(&LuabindPcall);

    try
    {
        ExportCore(*this);
        ExportMath(*this);
        ExportIni(*this);
        ExportFactory(*this);
        ExportGame(*this);
        ExportObjects(*this);
        ExportServerObjects(*this);
        ExportALife(*this);
        ExportPatrol(*this);
        ExportUi(*this);
        ExportAi(*this);
        ExportPlanner(*this);
        ExportEffects(*this);
    }
    catch (const std::exception& e)
    {
        host.Log(LogLevel::Error, std::string("Script engine exports failed: ") + e.what());
    }

    OpenLibraries();
    SetupRequire();
    SetupAutoLoad();
}

Engine::~Engine()
{
    DestroyAllObjects();
    if (mainMenu)
        ActivateMainMenu(false);
    startDialogObject.reset();
    mainMenu.reset();
    alife.reset();   // holds Lua objects
    factory.reset(); // holds Lua objects
    if (L && profiling)
        luaJIT_profile_stop(L);
    if (L)
        lua_close(L);
    if (CurrentEngine == this)
        CurrentEngine = nullptr;
}

Engine* Engine::Get(lua_State* state)
{
    lua_getfield(state, LUA_REGISTRYINDEX, EngineKey);
    Engine* engine = static_cast<Engine*>(lua_touserdata(state, -1));
    lua_pop(state, 1);
    return engine;
}

const char* Engine::Keep(const std::string& text)
{
    kept.push_back(text);
    return kept.back().c_str();
}

void Engine::Print(const std::string& text)
{
    if (printHandler)
        printHandler(text);
    else
        host.Log(LogLevel::Info, text);
}

void Engine::ReportMissing(const std::string& name)
{
    if (missingSet.insert(name).second)
    {
        missing.push_back(name);
        host.Log(LogLevel::Detail, "Script engine function not ported yet: " + name);
    }
}

ai::AiGraphs& Engine::Graphs()
{
    if (!graphs)
    {
        graphs = host.Graphs();
        if (!graphs)
            graphs = std::make_shared<ai::AiGraphs>(dataDir);
    }
    return *graphs;
}

Ini* Engine::SystemIni()
{
    if (!systemIni)
        systemIni = OpenConfig("system.ltx");
    return systemIni.get();
}

Ini* Engine::GameIni()
{
    if (!gameIni)
        gameIni = OpenConfig("game.ltx");
    return gameIni.get();
}

std::unique_ptr<Ini> Engine::OpenConfig(const std::string& relative) const
{
    std::string path = relative;
    std::replace(path.begin(), path.end(), '\\', '/');
    Host* h = &host;
    return std::make_unique<Ini>(configDir + "/" + path,
        [h](const std::string& p, std::string& text) { return h->ReadFile(p, text); },
        [h](const std::string& folder, const std::string& mask) { return h->ListFiles(folder, mask); });
}

std::unique_ptr<Ini> Engine::ParseConfig(const std::string& text) const
{
    Host* h = &host;
    return std::make_unique<Ini>(text, configDir + "/",
        [h](const std::string& p, std::string& t) { return h->ReadFile(p, t); },
        [h](const std::string& folder, const std::string& mask) { return h->ListFiles(folder, mask); });
}

void Engine::OpenLibraries()
{
    const struct
    {
        const char* name;
        lua_CFunction open;
    } libraries[] = {
        {"", luaopen_base},
        {LUA_LOADLIBNAME, luaopen_package},
        {LUA_TABLIBNAME, luaopen_table},
        {LUA_IOLIBNAME, luaopen_io},
        {LUA_OSLIBNAME, luaopen_os},
        {LUA_MATHLIBNAME, luaopen_math},
        {LUA_STRLIBNAME, luaopen_string},
        {LUA_BITLIBNAME, luaopen_bit},
        {LUA_FFILIBNAME, luaopen_ffi},
        {LUA_DBLIBNAME, luaopen_debug},
        {LUA_JITLIBNAME, luaopen_jit},
    };
    for (const auto& library : libraries)
    {
        lua_pushcfunction(L, library.open);
        lua_pushstring(L, library.name);
        lua_call(L, 1, 0);
    }
    lua_pushcfunction(L, &Engine::PrintFn);
    lua_setfield(L, LUA_GLOBALSINDEX, "print");
    lua_pushcfunction(L, &Engine::MissingFn);
    lua_setfield(L, LUA_GLOBALSINDEX, "__noolith_missing");
    // The scripts use math.random without seeding it: X-Ray seeds it.
    luaL_dostring(L, "math.randomseed(os.time()) math.random() math.random() math.random()");
}

void Engine::SetupRequire()
{
    // table.insert(package.loaders, 2, loader): after package.preload, before package.path.
    lua_getfield(L, LUA_GLOBALSINDEX, "table");
    lua_getfield(L, -1, "insert");
    lua_remove(L, -2);
    lua_getfield(L, LUA_GLOBALSINDEX, "package");
    lua_getfield(L, -1, "loaders");
    lua_remove(L, -2);
    lua_pushinteger(L, 2);
    lua_pushcfunction(L, &Engine::RequireLoader);
    lua_call(L, 3, 0);
}

void Engine::SetupAutoLoad()
{
    luaL_newmetatable(L, "XRAY_AutoLoadMetaTable");
    lua_pushcfunction(L, &Engine::AutoLoad);
    lua_setfield(L, -2, "__index");
    lua_pop(L, 1);
    lua_getfield(L, LUA_GLOBALSINDEX, GlobalNamespace);
    luaL_getmetatable(L, "XRAY_AutoLoadMetaTable");
    lua_setmetatable(L, -2);
    lua_pop(L, 1);
}

int Engine::AutoLoad(lua_State* state)
{
    if (lua_gettop(state) < 2 || !lua_istable(state, 1) || !lua_isstring(state, 2))
    {
        lua_pushnil(state);
        return 1;
    }
    if (Engine* engine = Get(state))
    {
        const std::string name = lua_tostring(state, 2);
        if (!engine->ProcessFile(name, false) && !engine->ScriptExists(name))
            engine->unknownGlobals.insert(name);
    }
    lua_settop(state, 2);
    lua_rawget(state, 1);
    return 1;
}

int Engine::PrintFn(lua_State* state)
{
    std::string line;
    const int count = lua_gettop(state);
    for (int i = 1; i <= count; ++i)
    {
        if (i > 1)
            line += '\t';
        line += Describe(state, i);
    }
    if (Engine* engine = Get(state))
        engine->Print(line);
    return 0;
}

int Engine::MissingFn(lua_State* state)
{
    if (Engine* engine = Get(state))
        if (const char* name = lua_tostring(state, 1))
            engine->ReportMissing(name);
    return 0;
}

int Engine::RequireLoader(lua_State* state)
{
    // require("scripts.folder.file") -> <game data>/scripts/folder/file.script (gamedata_module_loader).
    bool failed = false;
    {
        Engine* engine = Get(state);
        const char* module = lua_tostring(state, 1);
        if (!engine || !module)
            return 0;
        std::string name = module;
        std::replace(name.begin(), name.end(), '.', '/');
        // Anomaly's scripts require modules by their name alone (require("lua_extensions")), from
        // the scripts folder: that's looked at after the game data's root.
        std::string path = engine->dataDir + "/" + name + ".script";
        std::string text;
        if (!engine->host.ReadFile(path, text))
        {
            const std::string inScripts = engine->scriptsDir + "/" + name + ".script";
            if (!engine->host.ReadFile(inScripts, text))
            {
                lua_pushstring(state, ("\n\tno file '" + path + "' or '" + inScripts + "' in the game data").c_str());
                return 1;
            }
            path = inScripts;
        }
        failed = luaL_loadbuffer(state, text.data(), text.size(), ("@" + path).c_str()) != 0;
    }
    return failed ? lua_error(state) : 1;
}

int Engine::Traceback(lua_State* state)
{
    const char* message = lua_tostring(state, 1);
    if (!message)
    {
        lua_pushstring(state, "(error object is not a string)");
        message = lua_tostring(state, -1);
    }
    luaL_traceback(state, state, message, 1);
    return 1;
}

bool Engine::Call(int args, int results, std::string& error)
{
    const int function = lua_gettop(L) - args;
    lua_pushcfunction(L, &Engine::Traceback);
    lua_insert(L, function);
    const int result = lua_pcall(L, args, results, function);
    if (result != 0)
        error = PopString(L);
    lua_remove(L, function);
    return result == 0;
}

bool Engine::LoadBuffer(const std::string& text, const std::string& chunk, const std::string& nameSpace, std::string& error)
{
    std::string buffer;
    if (!nameSpace.empty() && nameSpace != GlobalNamespace)
    {
        // X-Ray's file_header_old (script_engine.cpp), on the script's first line so its line
        // numbers stay: the namespace table "this", stored as <namespace>, the script's environment.
        std::string open, close;
        const std::vector<std::string> parts = Split(nameSpace, '.');
        for (size_t i = 0; i < parts.size(); ++i)
        {
            if (parts[i].empty())
            {
                error = "the namespace name " + nameSpace + " is incorrect";
                return false;
            }
            if (i > 0)
            {
                open += "{";
                close += "}";
            }
            open += parts[i] + "=";
        }
        buffer = "local function script_name() return \"" + nameSpace + "\" end local this = {} " + open + " this " + close +
                 " setmetatable(this, {__index = _G}) setfenv(1, this) ";
    }
    buffer += text;
    if (luaL_loadbuffer(L, buffer.data(), buffer.size(), chunk.c_str()) != 0)
    {
        error = PopString(L);
        return false;
    }
    return true;
}

bool Engine::DoFile(const std::string& file, const std::string& nameSpace)
{
    if (!L)
        return false;
    const int top = lua_gettop(L);
    std::string text;
    if (!host.ReadFile(file, text))
    {
        host.Log(LogLevel::Error, "Cannot open file \"" + file + "\"");
        return false;
    }
    std::string error;
    const std::string chunk = "@scripts\\" + file.substr(file.find_last_of('/') + 1);
    const bool ok = LoadBuffer(text, chunk, nameSpace, error) && Call(0, 0, error);
    if (!ok)
        host.Log(LogLevel::Error, error);
    lua_settop(L, top);
    return ok;
}

bool Engine::LoadGlobalNamespace()
{
    const bool save = reloadModules;
    reloadModules = true;
    const bool ok = ProcessFile(GlobalNamespace, false);
    reloadModules = save;
    return ok;
}

bool Engine::ProcessFile(const std::string& name, bool warnIfMissing)
{
    const std::string key = Lower(name);
    if (!warnIfMissing && missingFiles.count(key))
        return false;
    if (reloadModules || (!name.empty() && !NamespaceLoaded(name)))
    {
        const auto it = scripts.find(key.empty() ? "_g" : key);
        if (it == scripts.end())
        {
            if (warnIfMissing)
                host.Log(LogLevel::Error, "Cannot open file \"" + name + ".script\"");
            else
                missingFiles.insert(key);
            return false;
        }
        reloadModules = false;
        return DoFile(it->second, name.empty() ? std::string(GlobalNamespace) : name);
    }
    return true;
}

bool Engine::NamespaceLoaded(const std::string& name)
{
    if (!L)
        return false;
    const int top = lua_gettop(L);
    lua_pushstring(L, GlobalNamespace);
    lua_rawget(L, LUA_GLOBALSINDEX);
    bool loaded = !name.empty();
    for (const std::string& part : Split(name, '.'))
    {
        if (part.empty() || !lua_istable(L, -1))
        {
            loaded = false;
            break;
        }
        lua_pushstring(L, part.c_str());
        lua_rawget(L, -2);
        lua_remove(L, -2);
        if (lua_isnil(L, -1))
        {
            loaded = false;
            break;
        }
        if (!lua_istable(L, -1))
        {
            host.Log(LogLevel::Error, "The namespace name " + name + " is already used by something that isn't a table.");
            loaded = false;
            break;
        }
    }
    lua_settop(L, top);
    return loaded;
}

bool Engine::ScriptExists(const std::string& name) const { return scripts.count(Lower(name)) != 0; }

std::vector<std::string> Engine::ScriptNames() const
{
    std::vector<std::string> names;
    for (const auto& pair : scripts)
        names.push_back(pair.first);
    return names;
}

bool Engine::CompileScript(const std::string& name, std::string& error)
{
    const auto it = scripts.find(Lower(name));
    if (!L || it == scripts.end())
    {
        error = "there is no script " + name;
        return false;
    }
    std::string text;
    if (!host.ReadFile(it->second, text))
    {
        error = "cannot read " + it->second;
        return false;
    }
    const std::string nameSpace = Lower(name) == "_g" ? std::string(GlobalNamespace) : name;
    if (!LoadBuffer(text, "@scripts\\" + it->second.substr(it->second.find_last_of('/') + 1), nameSpace, error))
        return false;
    lua_pop(L, 1);
    return true;
}

bool Engine::RunScript(const std::string& name, std::string& error)
{
    const auto it = scripts.find(Lower(name));
    if (!L || it == scripts.end())
    {
        error = "there is no script " + name;
        return false;
    }
    std::string text;
    if (!host.ReadFile(it->second, text))
    {
        error = "cannot read " + it->second;
        return false;
    }
    const int top = lua_gettop(L);
    const std::string nameSpace = Lower(name) == "_g" ? std::string(GlobalNamespace) : name;
    const bool ok = LoadBuffer(text, "@scripts\\" + it->second.substr(it->second.find_last_of('/') + 1), nameSpace, error) &&
                    Call(0, 0, error);
    lua_settop(L, top);
    return ok;
}

bool Engine::RunString(const std::string& code, std::string& error, std::vector<std::string>* results)
{
    if (!L)
    {
        error = "no Lua virtual machine";
        return false;
    }
    const int top = lua_gettop(L);
    const std::string expression = "return " + code;
    if (luaL_loadbuffer(L, expression.data(), expression.size(), "=console") != 0)
    {
        lua_pop(L, 1);
        if (luaL_loadbuffer(L, code.data(), code.size(), "=console") != 0)
        {
            error = PopString(L);
            lua_settop(L, top);
            return false;
        }
    }
    const bool ok = Call(0, LUA_MULTRET, error);
    if (ok && results)
        for (int i = top + 1; i <= lua_gettop(L); ++i)
            results->push_back(Describe(L, i));
    lua_settop(L, top);
    return ok;
}

bool Engine::FunctionObject(const std::string& name, int luaType, int& stackIndexOut)
{
    // CScriptEngine::function_object / object(namespace, name): load the namespace, find the name.
    if (!L || name.empty())
        return false;
    std::string nameSpace = GlobalNamespace, member = name;
    const size_t dot = name.find_last_of('.');
    if (dot != std::string::npos)
    {
        nameSpace = name.substr(0, dot);
        member = name.substr(dot + 1);
        const size_t first = nameSpace.find('.');
        if (nameSpace != GlobalNamespace)
            ProcessFile(first == std::string::npos ? nameSpace : nameSpace.substr(0, first), false);
    }
    // CScriptEngine::object: the namespace's own fields only (raw), so neither a global of the same
    // name (the namespace's __index is _G) nor the auto-load of a script by that name answers.
    lua_pushstring(L, GlobalNamespace);
    lua_rawget(L, LUA_GLOBALSINDEX);
    if (nameSpace != GlobalNamespace)
        for (const std::string& part : Split(nameSpace, '.'))
        {
            if (!lua_istable(L, -1))
                break;
            lua_pushstring(L, part.c_str());
            lua_rawget(L, -2);
            lua_remove(L, -2);
        }
    if (!lua_istable(L, -1))
    {
        lua_pop(L, 1);
        return false;
    }
    lua_pushstring(L, member.c_str());
    lua_rawget(L, -2);
    lua_remove(L, -2);
    if (lua_type(L, -1) != luaType)
    {
        lua_pop(L, 1);
        return false;
    }
    stackIndexOut = lua_gettop(L);
    return true;
}

bool Engine::CallFunction(const std::string& name, std::string& error)
{
    const int top = lua_gettop(L);
    int index = 0;
    if (!FunctionObject(name, LUA_TFUNCTION, index))
    {
        error = "there is no function " + name;
        return false;
    }
    const bool ok = Call(0, 0, error);
    lua_settop(L, top);
    return ok;
}

bool Engine::Start()
{
    if (!L)
        return false;
    bool ok = true;
    RegisterCatalogue();
    if (!LoadGlobalNamespace())
        ok = false;

    // CAI_Space::RegisterScriptClasses: script.ltx [common] class_registrators, each called with the factory.
    std::unique_ptr<Ini> scriptLtx = OpenConfig("script.ltx");
    if (scriptLtx->SectionExist("common"))
    {
        const std::string* registrators = scriptLtx->ReadString("common", "class_registrators");
        const std::string list = registrators ? *registrators : std::string();
        for (uint32_t i = 0; i < ItemCount(list); ++i)
        {
            const std::string name = GetItem(list, i);
            const int top = lua_gettop(L);
            int index = 0;
            std::string error;
            if (!FunctionObject(name, LUA_TFUNCTION, index))
            {
                host.Log(LogLevel::Error, "Cannot load class registrator " + name + "!");
                ok = false;
                lua_settop(L, top);
                continue;
            }
            luabind::object(L, factory.get()).push(L);
            if (!Call(1, 0, error))
            {
                host.Log(LogLevel::Error, error);
                ok = false;
            }
            lua_settop(L, top);
        }
    }
    factory->ExportClsid();

    // CAI_Space::LoadCommonScripts: script.ltx [common] script, each loaded into the global
    // namespace with its <name>_initialize called (CScriptEngine::load_file).
    const std::string* common = scriptLtx->ReadString("common", "script");
    const std::string list = common ? *common : std::string();
    for (uint32_t i = 0; i < ItemCount(list); ++i)
    {
        const std::string name = GetItem(list, i);
        if (!ProcessFile(name, true))
        {
            ok = false;
            continue;
        }
        std::string error;
        const std::string initializer = name + "_initialize";
        int index = 0;
        const int top = lua_gettop(L);
        if (FunctionObject(initializer, LUA_TFUNCTION, index) && !Call(0, 0, error))
        {
            host.Log(LogLevel::Error, error);
            ok = false;
        }
        lua_settop(L, top);
    }
    started = true;
    return ok;
}
} // namespace noolith::script
