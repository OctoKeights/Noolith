#pragma once

// game_object (CScriptGameObject, the parts ported so far) and object_binder (CScriptBinderObject),
// for the script core's files that pass or keep level objects (ScriptObjects.cpp has the rest).
// Includes luabind: never include it where Unreal headers are.

#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"
#include "ScriptPlanner.h"

#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace noolith::script
{
class BinderObject;

// game_object
class GameObject
{
public:
    GameObject(Engine& inEngine, const ObjectSpawn& spawn) : desc(spawn), engine(inEngine) {}
    ~GameObject();

    uint16_t id() const { return desc.id; }
    const char* name() const { return desc.name.c_str(); }
    const char* section() const { return desc.section.c_str(); }
    uint32_t story_id() const { return 0xFFFFFFFFu; }
    int clsid() const { return desc.clsid; }
    // CEntityAlive::g_Alive: a person's or monster's from its server object's health (and false
    // from its death on); anything else is alive.
    bool alive() const;
    Fvector position() const { return Fvector().set(desc.position[0], desc.position[1], desc.position[2]); }
    Fvector direction() const { return Fvector().set(desc.direction[0], desc.direction[1], desc.direction[2]); }
    // The AI graphs' vertices under the object (from its position on the current level).
    uint32_t level_vertex_id() const;
    uint16_t game_vertex_id() const;

    // bind_object (adopt): the binder made by the section's script_binding. The scripts make it through
    // luabind (luabind_new, the C runtime's realloc), so it must go back the same way, not through
    // Unreal's operator delete: luabind::unique_ptr frees it as luabind does.
    void bind_object(BinderObject* binder);
    BinderObject* Binder() const { return binder.get(); }
    void ClearBinder();
    Engine& GetEngine() const { return engine; }

    // set_callback (CScriptGameObject::SetCallback): the script function for one of callback's
    // events (callback.on_item_take ...), with the object it's called on when given; a nil function
    // takes it off. The engine fires them with Callback() as the events come (only the death so far:
    // the level's items, trading and the tasks aren't ported).
    void SetCallback(int type, luabind::object function, luabind::object self);
    bool HasCallback(int type) const { return callbacks.count(type) != 0; }
    template <class... Args>
    void Callback(int type, Args&&... args) const;

    // motivation_action_manager: a person's planner (CStalkerPlanner, set up as it comes into the
    // level); nullptr for anything else.
    ScriptActionPlanner* MotivationPlanner() const { return motivation.get(); }
    void SetMotivationPlanner(std::unique_ptr<ScriptActionPlanner> planner) { motivation = std::move(planner); }

    ObjectSpawn desc;
    bool binderFailed = false;
    bool plannerFailed = false; // a script's action or evaluator stopped with an error
    bool dead = false;
    bool invulnerable = false;
    // CRestrictedObject: the space restrictors it keeps out of and in (comma-separated names), its
    // server object's to start with (the base ones), then as its scripts add and remove them.
    std::string baseOutRestrictions, baseInRestrictions, outRestrictions, inRestrictions;
    bool takeItemsEnabled = true, canSelectWeapon = true;
    // CAI_Stalker::sniper_update_rate: updated at the shortest interval however far away (shedule_Scale 0).
    bool sniperUpdateRate = false;
    // Talking and trading, as the scripts set them (trading isn't ported yet).
    bool talkEnabled = false, breakTalkAllowed = true, tradeEnabled = true;
    std::string startDialog, tipText;
    // A person's or monster's condition besides its health (CEntityCondition), 0..1.
    float psyHealth = 1.0f, power = 1.0f, radiation = 0.0f, bleeding = 0.0f, morale = 1.0f;

    // What a person's scripts ask of its body (CStalkerMovementManager, CSightManager, the
    // animation manager's script animations, CObjectHandler), kept as they set it. The states are
    // taken at once (no animations play the changes yet).
    struct PersonState
    {
        int bodyState = 1;        // MonsterSpace::EBodyState: crouch 0, stand 1
        int movementType = 2;     // EMovementType: walk 0, run 1, stand 2
        int mentalState = 1;      // EMentalState: danger 0, free 1, panic 2
        int pathType = 1;         // MovementManager::EPathType: game 0, level 1, patrol 2, none 3
        int detailPathType = 1;   // DetailPathManager::EDetailPathType
        uint32_t destLevelVertex = 0xFFFFFFFFu;
        uint16_t destGameVertex = 0xFFFF;
        uint32_t activeSlot = 0xFFFFFFFFu; // CInventory::m_iActiveSlot (NO_ACTIVE_SLOT)
        bool hasDesiredPosition = false, hasDesiredDirection = false;
        Fvector desiredPosition, desiredDirection;
        std::string patrolPath;
        int patrolStart = 0, patrolRoute = 0; // PatrolPathManager's start and route types
        bool patrolRandom = false;
        bool movementEnabled = true;
        int sightType = 0;        // SightManager::ESightType: the current direction
        Fvector sightVector;
        uint16_t sightObject = 0xFFFF;
        bool sightTorso = false;
        int itemAction = -1;      // MonsterSpace::EObjectAction
        uint16_t itemObject = 0xFFFF;
        struct Animation
        {
            std::string name;
            bool handUsage = false;
            bool useMovementController = false;
        };
        std::vector<Animation> animations; // the script animations still to play, the first playing
    } person;

    // CSoundPlayer's part that's ported: the prefix and the sounds added by their internal type
    // (the files of each, found once per prefix for every object), the mask.
    std::string soundPrefix;
    std::map<uint32_t, std::shared_ptr<const std::vector<std::string>>> sounds;
    uint32_t soundMask = 0;
    // The sounds it says (CSoundPlayer::m_playing_sounds): the host's handle and when it counts as
    // over (time_global ms: its start, its length and the stop delay).
    struct PlayingSound
    {
        uint32_t handle = 0;
        uint32_t stopTime = 0;
        uint32_t startTime = 0;
    };
    std::vector<PlayingSound> playingSounds;
    void StopSounds();
    bool deathSoundEnabled = true;

private:
    struct ScriptCallback
    {
        luabind::object function;
        luabind::object self;
    };
    Engine& engine;
    luabind::unique_ptr<BinderObject> binder;
    std::map<int, ScriptCallback> callbacks;
    std::unique_ptr<ScriptActionPlanner> motivation;
};

// object_binder
class BinderObject
{
public:
    explicit BinderObject(GameObject* object) : m_object(object) {}
    virtual ~BinderObject() = default;

    virtual void reinit() {}
    virtual void reload(const char*) {}
    virtual bool net_Spawn(luabind::object) { return true; }
    virtual void net_Destroy() {}
    virtual void shedule_Update(uint32_t) {}
    virtual bool net_SaveRelevant() { return false; }
    virtual void net_Relcase(GameObject*) {}

    GameObject* m_object = nullptr;
};

// A person's and a monster's functions of game_object (ScriptPeople.cpp), added to its class.
void ExportPeople(Engine& engine, luabind::class_<GameObject>& gameObject);
// What a person or monster takes from its server object as it comes into the level (its space restrictions).
void PreparePerson(GameObject& object);
// The dialogs' classes and game_object's talking functions (ScriptDialogs.cpp), added to its class.
void ExportDialogs(Engine& engine, luabind::class_<GameObject>& gameObject);
// The tasks' classes and game_object's task functions (ScriptTasks.cpp), added to its class.
void ExportTasks(Engine& engine, luabind::class_<GameObject>& gameObject);
// game_object's news functions (ScriptNews.cpp), added to its class.
void ExportNews(luabind::class_<GameObject>& gameObject);
// game_object's inventory functions (ScriptInventory.cpp), added to its class.
void ExportInventory(luabind::class_<GameObject>& gameObject);
// game_object's trading terms (ScriptTrade.cpp), added to its class.
void ExportTrade(luabind::class_<GameObject>& gameObject);
// CInventoryOwner::TransferInfo: an object comes to know an info portion (its actions run, the
// portions it makes stale go, the actor's info callback fires) or stops knowing it. False if
// nothing changed.
bool TransferInfoPortion(Engine& engine, uint16_t id, const char* info, bool give);
// buy_item_condition_factor of a trader's terms (CTradeParameters): the worst condition they buy an item in.
float TraderBuyConditionFactor(Engine& engine, uint16_t id);
// A value of the scripts' callback table (callback.death): the game's own numbering; -1 if none.
int ScriptCallbackId(lua_State* L, const char* name);

template <class... Args>
void GameObject::Callback(int type, Args&&... args) const
{
    auto it = callbacks.find(type);
    if (it == callbacks.end())
        return;
    // Copies: the callback may well set or take off callbacks itself.
    luabind::object function = it->second.function;
    const luabind::object self = it->second.self;
    try
    {
        if (self.is_valid())
            function(self, std::forward<Args>(args)...);
        else
            function(std::forward<Args>(args)...);
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The callback " + std::to_string(type) + " of " + desc.name + ": " + e.what());
    }
}
} // namespace noolith::script
