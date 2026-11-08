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

    bool online = false;
    uint32_t levelVertexId = 0xFFFFFFFFu;
    uint16_t gameVertexId = 0xFFFF;
    uint32_t storyId = 0xFFFFFFFFu;
    bool switchOnline = true, switchOffline = true, isInteractive = true, usedAiLocations = true, visibleForMap = true;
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
