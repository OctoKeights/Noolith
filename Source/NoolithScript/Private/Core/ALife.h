#pragma once

// Server objects and the A-Life simulator, the parts ported so far (ScriptALife.cpp).

#include "LuaInclude.h"
#include "ScriptMath.h"

#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace noolith::script
{
class Engine;

// cse_abstract (CSE_Abstract)
class ServerAbstract
{
public:
    explicit ServerAbstract(const char* section);
    virtual ~ServerAbstract() = default;

    int clsid() const { return scriptClsid; }

    uint16_t id = 0xFFFF;
    uint16_t parentId = 0xFFFF;
    uint16_t scriptVersion = 0;
    Fvector position;
    Fvector angle;
    std::string sectionName; // s_name
    std::string nameReplace; // the object's own name ("actor", "zat_stalker_12345")
    int scriptClsid = -1;
};

// cse_alife_object (CSE_ALifeObject)
class ServerALifeObject : public ServerAbstract
{
public:
    explicit ServerALifeObject(const char* section) : ServerAbstract(section) {}

    bool can_switch_online() const { return switchOnline; }
    void can_switch_online(bool value) { switchOnline = value; }
    bool can_switch_offline() const { return switchOffline; }
    void can_switch_offline(bool value) { switchOffline = value; }
    bool interactive() const { return isInteractive; }
    bool used_ai_locations() const { return usedAiLocations; }
    void use_ai_locations(bool value) { usedAiLocations = value; }
    bool visible_for_map() const { return visibleForMap; }
    void visible_for_map(bool value) { visibleForMap = value; }
    bool can_save() const { return true; }
    // move_offline: the simulator moves the object along the game graph while it's offline
    // (X-Ray's flOfflineNoMove, the other way round).
    bool move_offline() const { return movesOffline; }
    void move_offline(bool value) { movesOffline = value; }

    bool online = false;
    uint32_t levelVertexId = 0xFFFFFFFFu;
    uint16_t gameVertexId = 0xFFFF;
    uint32_t storyId = 0xFFFFFFFFu;
    bool switchOnline = true, switchOffline = true, isInteractive = true, usedAiLocations = true, visibleForMap = true;
    bool movesOffline = true;
};

// cse_alife_dynamic_object (CSE_ALifeDynamicObject): what the simulator calls the scripts' server classes on.
class ServerDynamicObject : public ServerALifeObject
{
public:
    explicit ServerDynamicObject(const char* section) : ServerALifeObject(section) {}

    virtual void on_spawn() {}
    virtual void on_before_register() {}
    virtual void on_register() {}
    virtual void on_unregister() {}
    virtual void switch_online() {}
    virtual void switch_offline() {}
    virtual bool keep_saved_data_anyway() const { return false; }
};

// cse_visual (CSE_Visual): the object's model. Exported with no members, as X-Ray exports it.
class ServerVisual
{
public:
    virtual ~ServerVisual() = default;
    std::string visualName; // "actors\\hero\\stalker_hero_1"
    uint8_t visualFlags = 0;
};

// cse_alife_dynamic_object_visual (CSE_ALifeDynamicObjectVisual)
class ServerDynamicObjectVisual : public ServerDynamicObject, public ServerVisual
{
public:
    explicit ServerDynamicObjectVisual(const char* section);
};

// cse_alife_creature_abstract (CSE_ALifeCreatureAbstract): a living thing's team, squad and group
// (s_team, s_squad, s_group) and its health (fHealth, 0..1; alive while above 0).
class ServerCreatureAbstract : public ServerDynamicObjectVisual
{
public:
    explicit ServerCreatureAbstract(const char* section) : ServerDynamicObjectVisual(section) {}

    uint8_t g_team() const { return team; }
    uint8_t g_squad() const { return squad; }
    uint8_t g_group() const { return group; }
    bool alive() const { return health > 0.0f; }
    float get_health() const { return health; }
    // on_death(killer): the scripts' server classes override it (se_stalker's tells its smart terrain).
    virtual void on_death(ServerAbstract* killer) { (void)killer; }

    uint8_t team = 0, squad = 0, group = 0;
    float health = 1.0f;
};

// cse_alife_trader_abstract (CSE_ALifeTraderAbstract): a character's profile (its
// specific_character), community, rank, reputation and money.
class ServerTraderAbstract
{
public:
    virtual ~ServerTraderAbstract() = default;

    std::string characterProfile = "default"; // m_sCharacterProfile: the section's character_profile when it has one
    std::string characterName;
    std::string community = "stalker";
    int rank = 0;
    int reputation = 0;
    uint32_t money = 0;
};

// cse_ph_skeleton (CSE_PHSkeleton): the saved physics of a skeleton; nothing of it reaches the scripts.
class ServerPhSkeleton
{
public:
    virtual ~ServerPhSkeleton() = default;
};

// cse_alife_creature_actor (CSE_ALifeCreatureActor): the player's server object, se_actor's base.
class ServerCreatureActor : public ServerCreatureAbstract, public ServerTraderAbstract, public ServerPhSkeleton
{
public:
    explicit ServerCreatureActor(const char* section);
};

// alife_simulator (CALifeSimulator)
class ALifeSimulator
{
public:
    explicit ALifeSimulator(Engine& engine);
    ~ALifeSimulator();
    ALifeSimulator(const ALifeSimulator&) = delete;
    ALifeSimulator& operator=(const ALifeSimulator&) = delete;

    // A server object of the section's class (its script server class), in the registry.
    ServerDynamicObject* Create(const std::string& section, uint16_t id, const std::string& nameReplace);
    // register_object: on_before_register, on_register; then on_spawn. False if the script failed.
    bool Register(ServerDynamicObject* object);
    // The object's level and game vertices from its position on the current level (when it has none yet).
    void PlaceOnGraphs(ServerALifeObject* object) const;

    // CGameGraph's levels: a level's name by its id ("" if none), and the id of a name (0xFF if none).
    const char* LevelName(int levelId) const;
    int LevelId(const char* name) const;

    ServerDynamicObject* Actor() const { return Object(0); }
    ServerDynamicObject* Object(uint16_t id) const;
    ServerDynamicObject* ObjectByName(const char* name) const;
    // The object as the scripts hold it (its script class instance); nil if none.
    luabind::object ScriptObject(uint16_t id) const;

    // Info portions an object knows (actor: what has happened in the game).
    bool HasInfo(uint16_t id, const char* info) const;
    void GiveInfo(uint16_t id, const char* info);
    void DisableInfo(uint16_t id, const char* info);

    float SwitchDistance() const { return switchDistance; }
    void SwitchDistance(float distance) { switchDistance = distance; }

private:
    struct Entry
    {
        luabind::object script;
        ServerDynamicObject* pointer = nullptr;
    };
    Engine& engine;
    std::map<uint16_t, Entry> objects;
    std::map<uint16_t, std::vector<std::string>> infos;
    float switchDistance = 150.0f;
};
} // namespace noolith::script
