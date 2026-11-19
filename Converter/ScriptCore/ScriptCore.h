#pragma once

// Noolith's port of X-Ray's script engine (OpenXRay xrScriptEngine) and of the engine functions it
// gives the game's scripts. Plain C++ (17 and 20) with LuaJIT and luabind, no Unreal headers: the Unreal
// module wraps it (FNoolithScriptEngine), and the same code runs outside the engine for tests.

#include "NoolithData/Console.h"
#include "NoolithData/Scheduler.h"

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
namespace ui
{
class Context;     // NoolithData/Ui/UiCore.h: the UI's resources, cursor and draw list
class MainMenu;    // NoolithData/Ui/UiMainMenu.h: the main menu's dialogs
class KeyBindings; // NoolithData/Ui/UiInput.h
class GameUi;      // NoolithData/Ui/UiGame.h: the HUD, inventory and PDA
class SearchPartner; // NoolithData/Ui/UiActorMenu.h: a body's or a box's things in the search window
class TradePartner;  // NoolithData/Ui/UiActorMenu.h: a trader in the trade window
class Sequencer;     // NoolithData/Ui/UiSequencer.h: the intro, ending and tip sequences (game_tutorials.xml)
} // namespace ui
namespace game
{
class Actor;    // NoolithData/Game/Actor.h: the player's inventory and condition
class AllSpawn; // NoolithData/Game/AllSpawn.h: the game's spawn (all.spawn)
class Talk;     // NoolithData/Game/Dialog.h: a talk between the actor and a person
class TaskManager; // NoolithData/Game/Tasks.h: the actor's tasks
class NewsLog;     // NoolithData/Game/News.h: the actor's news
class TradeParameters; // NoolithData/Game/Trade.h: a trader's buying and selling terms
class PostProcessEffectors; // NoolithData/Game/PostProcess.h: the .ppe effectors playing
struct PostProcessInfo;
} // namespace game
namespace ai
{
class AiGraphs; // NoolithData/AiGraph.h: the level graphs, the game graph and the cross tables
} // namespace ai
} // namespace noolith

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

// A person or monster the simulator brought onto the level or took off it (Engine::TakeALifeSwitches).
struct ALifeSwitch
{
    uint16_t id = 0xFFFF;
    bool online = false;
    std::string name, section;
    std::string visual;       // its model ("actors\\stalker_neutral\\stalker_neutral_2_mask")
    float position[3] = {};   // X-Ray space
    float heading = 0.0f;     // radians: its torso's yaw (o_Angle.y until it moves)
    bool alive = true;
    bool stalker = false;     // a person (a trader too), else a monster
    uint16_t squad = 0xFFFF;  // its squad
    int squadIndex = 0;       // its place in the squad (0: the commander)
};

// Where an online person or monster is this frame, walking the level (Engine::CreaturePoses).
struct CreaturePose
{
    uint16_t id = 0xFFFF;
    float position[3] = {}; // X-Ray space
    float heading = 0.0f;   // radians (X-Ray's yaw)
    uint8_t movement = 0;   // 0 standing, 1 walking, 2 running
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

// A world sound the scripts play (sound_object, X-Ray's CScriptSound and its ref_sound).
struct SoundPlay
{
    std::string name;               // "anomaly\\teleport_incoming" (under sounds\, no extension)
    std::vector<std::string> tails; // attach_tail: sounds played one after another once it ends
    bool positioned = false;        // at position, else 2D (sm_2D; a stereo file is always 2D)
    float position[3] = {0.0f, 0.0f, 0.0f}; // X-Ray space
    bool looped = false;            // sm_Looped
    float delay = 0.0f;             // seconds before it starts
    float volume = 1.0f;            // times the file's own
    float frequency = 1.0f;
    float minDistance = 0.0f;       // metres; 0: the file's own
    float maxDistance = 0.0f;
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
    // A console command the scripts run that the game answers ("start server(...)", "quit",
    // "disconnect", "load_last_save", "vid_restart", ...); true if it was taken.
    virtual bool ExecuteConsole(const std::string& command)
    {
        (void)command;
        return false;
    }
    // A UI sound ("ui\ui_btn_click", a sound path without extension).
    virtual void PlayUiSound(const std::string& sound) { (void)sound; }
    // A console variable the scripts or the option dialogs changed ("snd_volume_eff", "0.5"): the
    // host applies the ones it honours.
    virtual void ConsoleVariableChanged(const std::string& name, const std::string& value)
    {
        (void)name;
        (void)value;
    }
    // The player's saved console variables (user.ltx), read when the engine starts and written by
    // "cfg_save" (the option dialogs' Apply).
    virtual bool ReadUserConfig(std::string& text)
    {
        text.clear();
        return false;
    }
    virtual void WriteUserConfig(const std::string& text) { (void)text; }
    // The folder of this game's saved games ($game_saves$), absolute, '/' separators.
    virtual std::string SavesDir() { return std::string(); }
    // The game's AI graphs, when the host keeps them (they outlive the engine, which restarts per
    // level); the engine reads its own when this gives nothing.
    virtual std::shared_ptr<ai::AiGraphs> Graphs() { return nullptr; }
    // The size in texels of a UI texture ("ui\ui_common"), when known.
    virtual bool TextureSize(const std::string& texture, float& width, float& height)
    {
        (void)texture;
        width = height = 0.0f;
        return false;
    }
    // level.set_weather(name, now): the game's weather by its name ("default_clear"), at once or
    // blended on from the current hour as CEnvironment::SetWeather does; false if there's none.
    virtual bool SetWeather(const std::string& name, bool now)
    {
        (void)name;
        (void)now;
        return false;
    }
    // level.get_weather(): the current weather's name.
    virtual std::string WeatherName() { return std::string(); }
    // level.enable_input() / disable_input(): the player's controls (movement, look and the game's
    // keys; X-Ray's g_bDisableAllInput). The dialogs' and menu's own input stays.
    virtual void SetInputEnabled(bool enabled) { (void)enabled; }
    // level.add_pp_effector(file, id, loop) / remove_pp_effector(id): a post-process effector
    // (anims\<file>.ppe) by the scripts' id; file is empty when it's removed.
    virtual void PostProcessEffector(int id, const std::string& file, bool loop)
    {
        (void)id;
        (void)file;
        (void)loop;
    }

    // The scripts' sounds (sound_object): the host plays one and answers for it by its handle
    // (0: none, such as a sound that isn't there). UpdateSound changes a playing sound's position,
    // volume, frequency and distances; a deferred stop lets it end softly.
    virtual uint32_t StartSound(const SoundPlay& play)
    {
        (void)play;
        return 0;
    }
    virtual void UpdateSound(uint32_t handle, const SoundPlay& now)
    {
        (void)handle;
        (void)now;
    }
    virtual void StopSound(uint32_t handle, bool deferred)
    {
        (void)handle;
        (void)deferred;
    }
    // Still playing, or waiting for its delay.
    virtual bool SoundPlaying(uint32_t handle)
    {
        (void)handle;
        return false;
    }
    // A sound's length in milliseconds, 0 if it isn't there.
    virtual uint32_t SoundLength(const std::string& name)
    {
        (void)name;
        return 0;
    }
    // A film's length in seconds by its texture's name ("intro\\intro_back"), 0 if the host can't
    // play it (the sequences' video items then pass at once, or last as long as their sound).
    virtual float VideoLength(const std::string& texture)
    {
        (void)texture;
        return 0.0f;
    }
    // The game's pause as the sequences ask for it (Device.Pause).
    virtual void SetPaused(bool paused) { (void)paused; }
    virtual bool IsPaused() { return false; }

    // The scripts' particle effects (particles_object): played at a place (X-Ray space), moved,
    // stopped (deferred: the particles already out live on), removed when the script object goes.
    virtual uint32_t StartParticles(const std::string& name, const float position[3])
    {
        (void)name;
        (void)position;
        return 0;
    }
    virtual void MoveParticles(uint32_t handle, const float position[3])
    {
        (void)handle;
        (void)position;
    }
    virtual void StopParticles(uint32_t handle, bool deferred)
    {
        (void)handle;
        (void)deferred;
    }
    virtual void RemoveParticles(uint32_t handle) { (void)handle; }
    virtual bool ParticlesPlaying(uint32_t handle)
    {
        (void)handle;
        return false;
    }
    // An effect or group with no time limit, which plays until it's stopped.
    virtual bool ParticlesLooped(const std::string& name)
    {
        (void)name;
        return false;
    }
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
    // One frame of the simulator (switching online and offline, the scheduler's updates), then
    // the level objects of the people and monsters on the level: made as they come online (with
    // their section's script_binding: xr_motivator, bind_monster), their frame (the binder's update,
    // a person's motivation planner), gone as they go offline.
    void UpdateALife(uint32_t deltaMs);
    // The game runs the simulation of its all.spawn.
    bool HasALife() const;

    // The scripts' sampling profiler (LuaJIT's luaJIT_profile_start: the call stack every
    // intervalMs, JIT-compiled code included): where the scripts' time goes between StartProfile
    // and StopProfile. One profile at a time.
    struct ProfileReport
    {
        int samples = 0;
        // The VM's states, then the functions with the most samples (their own, and with what they
        // call), then the lines with the most.
        std::string summary;
        // One line per call stack, root first, with its samples ("a;b;c 12"): flame graph tools
        // (speedscope, flamegraph.pl) read it.
        std::string folded;
    };
    void StartProfile(int intervalMs = 1);
    ProfileReport StopProfile(size_t top = 30);
    // LuaJIT's profiler counts timer ticks while no script runs too, and charges them to the next
    // line that runs: called before the scripts' frame (between frames nothing of theirs runs), it
    // drops the ticks gathered since.
    void DropProfileGap();
    bool IsProfiling() const { return profiling; }
    // The people and monsters that came onto the level or left it (not the actor), in order, since the last call.
    std::vector<ALifeSwitch> TakeALifeSwitches() { return std::move(alifeSwitches); }
    // One of them died on the level (killer: an object id, 0xFFFF none): its level object's death
    // callback, then the simulator's on_death.
    void ALifeDied(uint16_t id, uint16_t killer);
    // "6968 objects: 123 squads, 1090 people and monsters (14 online), 215 smart terrains; the actor on zaton"
    std::string DescribeALife() const;
    // The online people and monsters where they've walked to (after UpdateALife).
    std::vector<CreaturePose> CreaturePoses() const;
    // The game's all.spawn (nullptr before a game starts or when it has none).
    const game::AllSpawn* Spawn() const { return allSpawn.get(); }
    // The AI graphs (game_graph(), level.vertex_position and the rest), read on first use.
    ai::AiGraphs& Graphs();

    // The map's object spots (CMapManager: level.map_add_object_spot and the rest), by object id
    // and spot type: the hint and how many times it was added (map_has_object_spot's count).
    struct MapSpot
    {
        std::string hint;
        uint16_t count = 0;
        bool serializable = false;
    };
    std::map<uint16_t, std::map<std::string, MapSpot>>& MapSpots() { return mapSpots; }

    // The actor's statistics (CActorStatisticMgr, Shadow of Chernobyl's actor_stats): per section and detail,
    // the count and the points; and the people in the PDA's ranking (add_human_to_top_list).
    struct StatDetail
    {
        int count = 0;
        int points = 0;
    };
    std::map<std::string, std::map<std::string, StatDetail>>& ActorStatistics() { return actorStatistics; }
    std::set<uint16_t>& Ranking() { return ranking; }

    // level.get_game_difficulty() (game_difficulty: novice 0, stalker 1, veteran 2, master 3).
    int GameDifficulty() const { return gameDifficulty; }
    void SetGameDifficulty(int difficulty) { gameDifficulty = difficulty; }
    // The console's variables (CConsole: get_float, the options' token lists, "name value").
    noolith::Console& GetConsole() { return console; }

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
    // Talking (NoolithData/Game/Dialog.h). StartTalk: the actor tries to talk to a person on the
    // level, as the use key does (CActor::RunTalkDialog): false if they won't (talking not
    // allowed by their scripts, one of the two dead) or the game has no dialogs. Talk(): the one
    // talk there can be (Active() while it's on): what was said, the questions to pick from
    // (Ask), kept current by Update() each frame. The texts are string table ids mostly.
    bool StartTalk(uint16_t partnerId);
    void StopTalk();
    game::Talk& Talk();
    // The person's scripts don't let the actor walk away from this talk.
    bool TalkBreakDisabled();
    // The dialog a person opens a talk with: the one their scripts set, else their character's.
    std::string StartDialogOf(uint16_t id);
    // The actor's tasks (NoolithData/Game/Tasks.h): what the PDA lists and the map points at.
    // Searching a body or a box, as the use key does on one (CActor::ActorUse on a dead
    // CInventoryOwner or a CInventoryBox, CUIGameSP::StartCarBody): false if it isn't one, isn't
    // dead, or is closed to searching. A dead person's info portions go to the actor
    // (CUIActorMenu::InitDeadBodySearchMode). The search window opens when the game's UI is on;
    // Search() gives what's shown and moves the things (nullptr when no search is on).
    bool StartSearch(uint16_t partnerId);
    // The post-process effectors the scripts and the game have on (level.add_pp_effector and the
    // rest, night vision): anims\<file> by an id, played by UpdatePostEffectors each frame, whose
    // result is what the front end applies to the picture.
    game::PostProcessEffectors& PostEffectors();
    bool AddPostEffector(int id, const std::string& file, bool cyclic);
    const game::PostProcessInfo& UpdatePostEffectors(float deltaSeconds);
    // The night vision key (CTorch::SwitchNightVision): on if the worn outfit or helmet has a
    // night vision (its nightvision_sect's pp_eff_name), off again. False if there's none to switch.
    bool SwitchNightVision();
    bool NightVisionOn();
    // What the use key would do with the object the actor looks at, as the HUD's tip (a string
    // table id; CActor's default object action): the object's own tip text if its scripts set
    // one, "character_use" for someone alive who will talk, "dead_character_use" for a body
    // that can be searched, a box's tip; empty for nothing.
    std::string UseTipOf(uint16_t id);
    void StopSearch();
    ui::SearchPartner* Search();
    // Trading with a person, as the talk window's Trade button does (CUIGameSP::StartTrade): false
    // if they don't trade or are dead. Their stock, money and prices come from their trading terms
    // (TradeTermsOfTrader) as CTrade::GetItemPrice works them out; the deal moves the item objects
    // and the money and fires the actor's trade callbacks. The trade window opens when the game's
    // UI is on; Trade() is the trader as the window sees them (nullptr when no trade is on).
    bool StartTrade(uint16_t partnerId);
    void StopTrade();
    ui::TradePartner* Trade();
    // UpdateTasks checks the ones in progress (UpdateALife does it each frame).
    game::TaskManager& Tasks();
    void UpdateTasks();
    // The actor's news (give_game_news): TakeNew() for the HUD's message list, All() for the PDA's
    // log. UpdateNews adds the delayed ones as their time comes (UpdateALife does it each frame).
    game::NewsLog& News();
    void UpdateNews();
    // The player's inventory and the actor's item objects in the simulation made to agree (what
    // the scripts gave or took, what the player picked up, used or dropped), with the actor's
    // on_item_take and on_item_drop callbacks. UpdateALife does it each frame; the scripts'
    // inventory functions before they look.
    void SyncActorInventory();
    // A trader's terms as their scripts set them (buy_condition, sell_condition, show_condition);
    // nullptr for someone whose scripts set none. Prices: game::TradePrice.
    const game::TradeParameters* TradeTermsOfTrader(uint16_t id);
    // The level objects made for the items someone carries go (their owner left the level).
    void DestroyItemObjectsOf(uint16_t owner);
    // The simulation released an object: its level object, if there is one, goes at the frame's end.
    void LevelObjectGone(uint16_t id) { pendingLevelObjects.emplace_back(id, false); }
    // The object has a script that is running (bound, and stopped by no error).
    bool ObjectRunning(const GameObject* object) const;

    // A string that lives as long as the engine (luabind keeps names as char pointers).
    const char* Keep(const std::string& text);
    // An object the engine keeps for the scripts (system_ini's ini_file and such), by name.
    std::shared_ptr<void>& Singleton(const std::string& key) { return singletons[key]; }

    // The UI (NoolithData/Ui): its resources, made on first use from the converted data at the
    // frame's screen size; the main menu (CMainMenu) the scripts' main_menu class fills.
    ui::Context& UiContext();
    bool HasUiContext() const { return uiContext != nullptr; }
    ui::MainMenu& MainMenu();
    ui::KeyBindings& Bindings();
    // "main_menu on" / "main_menu off": shows the game's main menu (the scripts' main_menu class
    // through the object factory, as CMainMenu::ReloadUI) or hides it. False if it couldn't be made.
    bool ActivateMainMenu(bool activate);
    bool IsMainMenuActive() const;
    // The in-game UI (the HUD, the inventory, the PDA) on the player the host keeps (it lives
    // across levels and script restarts). Active while a level is played: UiFrame draws it when the
    // main menu isn't up.
    ui::GameUi& GameUi();
    bool HasGameUi() const { return gameUi != nullptr; }
    void SetGameActor(game::Actor* actor);
    game::Actor* GameActor() const { return gameActor; }
    void SetGameUiActive(bool active) { gameUiActive = active; }
    bool IsGameUiActive() const { return gameUiActive; }
    // level.show_indicators() / hide_indicators(): the HUD's indicators (CUIGameCustom::ShowGameIndicators).
    void SetHudVisible(bool visible);
    bool HudVisible() const { return hudVisible; }
    // level.show_weapon(): the weapon in the hands drawn or not (psHUD_Flags' HUD_WEAPON_RT2).
    void SetWeaponShown(bool shown) { weaponShown = shown; }
    bool WeaponShown() const { return weaponShown; }
    // The actor's hide_weapon and restore_weapon (CActor::SetWeaponHideState with every slot): each
    // hide blocks the weapon until a restore takes it back (a no-weapon zone, a cutscene).
    void BlockWeapon(bool block) { weaponBlocks = block ? weaponBlocks + 1 : (weaponBlocks > 0 ? weaponBlocks - 1 : 0); }
    bool WeaponBlocked() const { return weaponBlocks > 0; }
    // The sequences of game_tutorials.xml (game.start_tutorial: the intro and ending films and
    // slides, the credits, the first tips; CUISequencer, X-Ray's g_tutorial). One plays at a time.
    bool StartTutorial(const std::string& name);
    void StopTutorial();
    bool HasActiveTutorial() const;
    ui::Sequencer* Tutorial() const { return tutorial.get(); }
    // A key pressed while a sequence plays: true if the sequence took it.
    bool TutorialKey(int dik);
    // A frame of the UI: the clock, the main menu's (or the game's) update and its draw list (UiContext().draw).
    void UiFrame(uint32_t timeMs);
    // The console as the scripts see it: the commands the engine answers itself, then the host's.
    void ExecuteConsole(const std::string& command);

    // CScriptEngine::function_object: "namespace.name" (loading the namespace) of the given Lua type.
    bool FunctionObject(const std::string& name, int luaType, int& stackIndexOut);

    // Error text with a traceback for the value on top of the stack (pcall message handler).
    static int Traceback(lua_State* L);

private:
    bool DoFile(const std::string& file, const std::string& nameSpace);
    bool LoadBuffer(const std::string& text, const std::string& chunk, const std::string& nameSpace, std::string& error);
    // The people's and monsters' level objects: the ones that came online or went offline this
    // frame, then the frame of those on the level.
    void UpdateLevelObjects(uint32_t deltaMs);
    // An online person's or monster's turn in the scheduler: CGameObject::shedule_Update (its binder's
    // update), then a person's brain (CAI_Stalker::Think: the motivation planner).
    void ScheduledUpdate(uint16_t id, uint32_t dt);
    void LevelObjectDied(uint16_t id, uint16_t killer);
    bool Call(int args, int results, std::string& error);
    void OpenLibraries();
    void SetupAutoLoad();
    void SetupRequire();
    void RegisterCatalogue();

    static void ProfileSample(void* data, lua_State* state, int samples, int vmstate);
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
    std::shared_ptr<game::AllSpawn> allSpawn;
    std::vector<ALifeSwitch> alifeSwitches;
    std::vector<std::pair<uint16_t, bool>> pendingLevelObjects; // id, online
    // Engine.Sheduler, for the people and monsters on the level (the actor's frame is its host's).
    ObjectScheduler levelScheduler;
    std::shared_ptr<ai::AiGraphs> graphs;
    int gameDifficulty = 1; // g_game_difficulty gd_stalker, the game's default
    std::map<uint16_t, std::map<std::string, MapSpot>> mapSpots;
    std::map<std::string, std::map<std::string, StatDetail>> actorStatistics;
    std::set<uint16_t> ranking;
    noolith::Console console;
    std::map<uint16_t, std::unique_ptr<GameObject, GameObjectDeleter>> objects;
    struct UiDeleter
    {
        void operator()(ui::Context* context) const;
        void operator()(ui::MainMenu* menu) const;
        void operator()(ui::KeyBindings* bindings) const;
        void operator()(ui::GameUi* gameUi) const;
        void operator()(ui::Sequencer* sequencer) const;
    };
    std::unique_ptr<ui::Sequencer, UiDeleter> tutorial;
    std::map<std::string, uint32_t> tutorialSounds;
    std::unique_ptr<ui::Context, UiDeleter> uiContext;
    std::unique_ptr<ui::MainMenu, UiDeleter> mainMenu;
    std::unique_ptr<ui::KeyBindings, UiDeleter> bindings;
    std::unique_ptr<ui::GameUi, UiDeleter> gameUi;
    game::Actor* gameActor = nullptr;
    bool gameUiActive = false;
    bool hudVisible = true;
    bool weaponShown = true;
    int weaponBlocks = 0;
    std::shared_ptr<void> startDialogObject; // the scripts' main_menu instance while the menu is shown
    bool profiling = false;
    bool profileDropping = false;
    std::map<std::string, int> profileStacks; // root first, ';' between: samples
    std::map<std::string, int> profileLines;  // the leaf's module:line: samples
    std::map<char, int> profileStates;        // LuaJIT's VM state of each sample
};

// Engine functions for the scripts, by area (ScriptExports*.cpp).
void ExportCore(Engine& engine);    // log, flush, prefetch, bit_*, editor, user_name, time_global ...
void ExportMath(Engine& engine);    // vector, vector2, fcolor, flags16/32, Fbox, Frect
void ExportIni(Engine& engine);     // ini_file, system_ini, game_ini, create_ini_file
void ExportFactory(Engine& engine); // object_factory (the clsid table comes after the registrators)
void ExportGame(Engine& engine);    // game.CTime, game.time, game.get_game_time, get_console, getFS
void ExportServerObjects(Engine& engine); // net_packet, CALifeSmartTerrainTask, the cse_* classes
void ExportALife(Engine& engine);   // alife()
void ExportPatrol(Engine& engine);  // patrol (the paths of all.spawn), level.patrol_path_exists
void ExportObjects(Engine& engine); // game_object, object_binder, device(), level basics
void ExportUi(Engine& engine);      // CUIWindow and the controls, CScriptXmlInit, CUIScriptWnd, ui_events, main_menu
void ExportAi(Engine& engine);      // game_graph() with its vertices and levels, gg_*, level.vertex_position/vertex_id/...
void ExportPlanner(Engine& engine); // world_property, world_state, property_storage, property_evaluator, action_base, action_planner, planner_action
void ExportEffects(Engine& engine); // sound_object, particles_object

// date_time.cpp's generate_time and split_time: X-Ray's game time for a date, and back.
uint64_t XrayGenerateTime(uint32_t year, uint32_t month, uint32_t day, uint32_t hour, uint32_t minute, uint32_t second, uint32_t ms = 0);
void XraySplitTime(uint64_t time, uint32_t& year, uint32_t& month, uint32_t& day, uint32_t& hour, uint32_t& minute, uint32_t& second, uint32_t& ms);
} // namespace noolith::script
