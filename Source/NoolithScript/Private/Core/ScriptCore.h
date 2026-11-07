#pragma once

// Noolith's port of X-Ray's script engine (OpenXRay xrScriptEngine) and of the engine functions it
// gives the game's scripts. Plain C++ (17 and 20) with LuaJIT and luabind, no Unreal headers: the Unreal
// module wraps it (FNoolithScriptEngine), and the same code runs outside the engine for tests.

#include <cstdint>
#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <vector>

struct lua_State;

namespace noolith
{
class Ini; // NoolithData/Ini.h (X-Ray's CInifile), found here as noolith::Ini
}

namespace noolith::script
{
class ObjectFactory;
class GameObject;
class ALifeSimulator;
struct ALifeDeleter
{
    void operator()(ALifeSimulator* simulator) const;
};
struct GameObjectDeleter
{
    void operator()(GameObject* object) const;
};

// What a level object is when it comes into the level (X-Ray space: metres, x right, y up, z forward).
struct ObjectSpawn
{
    uint16_t id = 0;
    std::string name;    // "actor", "zat_stalker_123"
    std::string section; // its system.ltx section: "actor"
    int clsid = -1;      // script clsid
    float position[3] = {};
    float direction[3] = {0, 0, 1};
};

// The frame as device() shows it to the scripts (X-Ray space).
struct FrameInfo
{
    uint32_t frame = 0;
    // The game's time this frame moved on by (CRenderDevice fTimeDelta, dwTimeDelta): the same
    // delta time_global() adds up and the binders' update gets.
    float deltaSeconds = 0.0f;
    uint32_t deltaMs = 0;
    float cameraPosition[3] = {};
    float cameraDirection[3] = {0, 0, 1};
    float cameraTop[3] = {0, 1, 0};
    float cameraRight[3] = {1, 0, 0};
    float fov = 67.5f; // vertical, in degrees (X-Ray's fFOV)
    uint32_t width = 1920, height = 1080;
};

enum class LogLevel
{
    Detail, // only when asked for (the engine functions not ported yet, as they're met)
    Info,
    Warning,
    Error
};

// What the script engine needs from the program running it.
struct Host
{
    virtual ~Host() = default;
    virtual void Log(LogLevel level, const std::string& text) = 0;
    // Reads a file (absolute path, '/' separators; case-insensitive as on Windows).
    virtual bool ReadFile(const std::string& path, std::string& text) = 0;
    // File names (not paths) in a folder matching a wildcard such as "*.ltx".
    virtual std::vector<std::string> ListFiles(const std::string& folder, const std::string& mask) = 0;
    virtual bool FileExists(const std::string& path)
    {
        std::string text;
        return ReadFile(path, text);
    }
    // time_global(): milliseconds of game time since the game started, the frames' deltaMs added up
    // (it stops while the game is paused, as X-Ray's dwTimeGlobal).
    virtual uint32_t TimeGlobal() { return 0; }
    // Game time, X-Ray's _TIME_ID: milliseconds since 1 January of year 1 (XrayGenerateTime).
    virtual uint64_t GameTime() { return 0; }
    virtual FrameInfo Frame() { return FrameInfo(); }
};

class Engine
{
public:
    // dataDir: a converted game's folder (scripts\ and configs\ inside it).
    Engine(Host& host, const std::string& dataDir);
    ~Engine();
    Engine(const Engine&) = delete;
    Engine& operator=(const Engine&) = delete;

    static Engine* Get(lua_State* L);
    // The engine made last (ini_file's constructor has no Lua state to find it by).
    static Engine* Current();

    lua_State* State() const { return L; }
    Host& GetHost() const { return host; }
    const std::string& DataDir() const { return dataDir; }
    const std::string& ConfigDir() const { return configDir; }
    bool IsValid() const { return L != nullptr; }

    // X-Ray's start of the scripts (CAI_Space::SetupScriptEngine): _g.script, the class
    // registrators of script.ltx (class_registrator.register), the clsid table, the common scripts.
    // False if any part failed (the rest still runs); the errors are in the log.
    bool Start();
    bool IsStarted() const { return started; }

    // CScriptEngine::process_file_if_exists: loads a namespace's script unless it's loaded.
    bool ProcessFile(const std::string& name, bool warnIfMissing = true);
    bool NamespaceLoaded(const std::string& name);
    bool LoadGlobalNamespace();
    bool ScriptExists(const std::string& name) const;
    std::vector<std::string> ScriptNames() const;

    // Compiles a script inside its namespace header without running it.
    bool CompileScript(const std::string& name, std::string& error);
    // Runs a script's namespace (its top level), even if it ran already.
    bool RunScript(const std::string& name, std::string& error);
    // Runs a piece of Lua: an expression's values in results, or statements.
    bool RunString(const std::string& code, std::string& error, std::vector<std::string>* results = nullptr);
    // Calls a function by its full name ("_G.start_game_callback", "xr_logic.foo") without arguments.
    bool CallFunction(const std::string& name, std::string& error);

    // Script engine functions the scripts called that aren't ported yet (from the game's own list of
    // the engine's functions, lua_help.script), in the order first called.
    const std::vector<std::string>& MissingApi() const { return missing; }
    void ReportMissing(const std::string& name);
    // Globals the scripts read that nothing defines (X-Ray's auto-load found no script for them).
    const std::set<std::string>& UnknownGlobals() const { return unknownGlobals; }

    // Where print() and log() go (the host's log when unset).
    std::function<void(const std::string&)> printHandler;
    void Print(const std::string& text);
    void Log(LogLevel level, const std::string& text) const { host.Log(level, text); }

    // Configs (X-Ray's pSettings, pGameIni).
    Ini* SystemIni();
    Ini* GameIni();
    // An ini file from the configs folder ("misc\\smart_names.ltx").
    std::unique_ptr<Ini> OpenConfig(const std::string& relative) const;
    std::unique_ptr<Ini> ParseConfig(const std::string& text) const;

    ObjectFactory& Factory() { return *factory; }

    // The level the objects are on (level.name()).
    const std::string& LevelName() const { return levelName; }
    void SetLevelName(const std::string& name) { levelName = name; }
    // A new game (CALifeSimulator): alife() made, the scripts' start_game_callback (alife.ltx) called,
    // the actor's server object made and registered. False (with the error) if the callback failed.
    bool StartGame(std::string& error);
    // alife(); nullptr before a game starts.
    ALifeSimulator* ALife() const { return alife.get(); }

    // level.get_game_difficulty() (game_difficulty: novice 0, stalker 1, veteran 2, master 3).
    int GameDifficulty() const { return gameDifficulty; }
    void SetGameDifficulty(int difficulty) { gameDifficulty = difficulty; }

    // An object comes into the level: CScriptBinder binds it to its section's script_binding
    // (the actor: bind_stalker.actor_init), then its binder's reload, reinit and net_spawn run.
    // nullptr if its id is taken (the object there stays) or its script refused to spawn it (it's
    // destroyed then, as X-Ray does).
    GameObject* SpawnObject(const ObjectSpawn& spawn);
    // A frame of the object (its binder's update, X-Ray's shedule_Update); deltaMs: the frame's
    // (FrameInfo::deltaMs), so the scripts' timers and time_global() agree.
    void UpdateObject(GameObject* object, uint32_t deltaMs, const float position[3], const float direction[3]);
    // The object goes: its binder's net_destroy (where the scripts forget it), then the object.
    void DestroyObject(GameObject* object);
    void DestroyAllObjects();
    GameObject* FindObject(uint16_t id) const;
    // The object has a script that is running (bound, and stopped by no error).
    bool ObjectRunning(const GameObject* object) const;

    // A string that lives as long as the engine (luabind keeps names as char pointers).
    const char* Keep(const std::string& text);
    // An object the engine keeps for the scripts (system_ini's ini_file and such), by name.
    std::shared_ptr<void>& Singleton(const std::string& key) { return singletons[key]; }

    // CScriptEngine::function_object: "namespace.name" (loading the namespace) of the given Lua type.
    bool FunctionObject(const std::string& name, int luaType, int& stackIndexOut);

    // Error text with a traceback for the value on top of the stack (pcall message handler).
    static int Traceback(lua_State* L);

private:
    bool DoFile(const std::string& file, const std::string& nameSpace);
    bool LoadBuffer(const std::string& text, const std::string& chunk, const std::string& nameSpace, std::string& error);
    bool Call(int args, int results, std::string& error);
    void OpenLibraries();
    void SetupAutoLoad();
    void SetupRequire();
    void RegisterCatalogue();

    static int AutoLoad(lua_State* L);
    static int PrintFn(lua_State* L);
    static int RequireLoader(lua_State* L);
    static int MissingFn(lua_State* L);

    Host& host;
    lua_State* L = nullptr;
    std::string dataDir, scriptsDir, configDir;
    std::map<std::string, std::string> scripts; // lower-case name -> file
    std::set<std::string> missingFiles;
    bool reloadModules = false;
    bool started = false;
    std::vector<std::string> missing;
    std::set<std::string> missingSet;
    std::set<std::string> unknownGlobals;
    std::unique_ptr<Ini> systemIni, gameIni;
    std::unique_ptr<ObjectFactory> factory;
    std::deque<std::string> kept;
    std::map<std::string, std::shared_ptr<void>> singletons;
    std::string levelName;
    std::unique_ptr<ALifeSimulator, ALifeDeleter> alife;
    int gameDifficulty = 1; // g_game_difficulty gd_stalker, the game's default
    std::map<uint16_t, std::unique_ptr<GameObject, GameObjectDeleter>> objects;
};

// Engine functions for the scripts, by area (ScriptExports*.cpp).
void ExportCore(Engine& engine);    // log, flush, prefetch, bit_*, editor, user_name, time_global ...
void ExportMath(Engine& engine);    // vector, vector2, fcolor, flags16/32, Fbox, Frect
void ExportIni(Engine& engine);     // ini_file, system_ini, game_ini, create_ini_file
void ExportFactory(Engine& engine); // object_factory (the clsid table comes after the registrators)
void ExportGame(Engine& engine);    // game.CTime, game.time, game.get_game_time, get_console, getFS
void ExportALife(Engine& engine);   // alife(), cse_abstract, cse_alife_object, cse_alife_dynamic_object
void ExportObjects(Engine& engine); // game_object, object_binder, device(), level basics

// date_time.cpp's generate_time and split_time: X-Ray's game time for a date, and back.
uint64_t XrayGenerateTime(uint32_t year, uint32_t month, uint32_t day, uint32_t hour, uint32_t minute, uint32_t second, uint32_t ms = 0);
void XraySplitTime(uint64_t time, uint32_t& year, uint32_t& month, uint32_t& day, uint32_t& hour, uint32_t& minute, uint32_t& second, uint32_t& ms);
} // namespace noolith::script
