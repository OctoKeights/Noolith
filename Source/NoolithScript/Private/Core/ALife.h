#pragma once

// The A-Life simulator (OpenXRay xrGame/alife_simulator*.cpp), the parts ported so far: the object
// registry, a new game's objects from all.spawn, the objects the scripts create and release, and
// the info portions. The server entities it holds are in ServerEntities.h.

#include "ServerEntities.h"

#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
struct AllSpawn;
struct SpawnVertex;
} // namespace noolith

namespace noolith::script
{
class Engine;

// alife_simulator (CALifeSimulator)
class ALifeSimulator
{
public:
    explicit ALifeSimulator(Engine& engine);
    ~ALifeSimulator();
    ALifeSimulator(const ALifeSimulator&) = delete;
    ALifeSimulator& operator=(const ALifeSimulator&) = delete;

    // An object of the registry: the scripts' instance when its class is a script server class
    // (the C++ object lives inside it), else the engine's own.
    struct Entry
    {
        luabind::object script;
        std::unique_ptr<ServerDynamicObject> owned;
        ServerDynamicObject* pointer = nullptr;
        bool generic = false; // an engine class not ported: only the common header of its state was read
    };

    // A new game's objects (CALifeSpawnRegistry::load, then CALifeSimulatorBase::spawn_new_objects):
    // every spawn point of all.spawn, in its order, made by its class and read from its packet; then
    // all of them registered, the actor last with id 0 (its on_register fills the simulation's start
    // positions, which needs every smart terrain registered). Objects whose packet can't be read
    // are left out (logged).
    void SpawnNewObjects(const AllSpawn& spawns);
    // alife():create(section, position, level vertex, game vertex[, parent]) (CALifeSimulator::
    // spawn_item): a new object of the section's class with the next free id, named after its
    // section, registered. nullptr (with the reason) if the class isn't known.
    ServerDynamicObject* CreateObject(const std::string& section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
        uint16_t parent, std::string* error = nullptr);
    // alife():release(object): the objects inside it go first, then its on_unregister, then it.
    void Release(uint16_t id);
    // register_object: on_before_register, on_register; then on_spawn. False if the script failed.
    bool Register(ServerDynamicObject* object);
    // The two halves of Register, for registering many objects as X-Ray's load does (every
    // on_before_register first, then every on_register).
    bool BeforeRegister(ServerDynamicObject* object);
    bool FinishRegister(ServerDynamicObject* object);
    // The object's level and game vertices from its position on the current level (when it has none yet).
    void PlaceOnGraphs(ServerALifeObject* object) const;

    // CGameGraph's levels: a level's name by its id ("" if none), and the id of a name (0xFF if none).
    const char* LevelName(int levelId) const;
    int LevelId(const char* name) const;

    ServerDynamicObject* Actor() const { return Object(0); }
    ServerDynamicObject* Object(uint16_t id) const;
    ServerDynamicObject* ObjectByName(const char* name) const;
    ServerDynamicObject* StoryObject(uint32_t storyId) const;
    // The object as the scripts hold it (its script class instance, or the engine object); nil if none.
    luabind::object ScriptObject(uint16_t id) const;
    const std::map<uint16_t, Entry>& Objects() const { return objects; }

    // Info portions an object knows (actor: what has happened in the game).
    bool HasInfo(uint16_t id, const char* info) const;
    void GiveInfo(uint16_t id, const char* info);
    void DisableInfo(uint16_t id, const char* info);

    float SwitchDistance() const { return switchDistance; }
    void SwitchDistance(float distance) { switchDistance = distance; }
    Engine& GetEngine() const { return engine; }

    // What the simulator holds, for the console: counts by class, the spawn packets whose state
    // didn't read to its end, the engine classes not ported.
    std::string Report() const;
    // One object's data, or "" if there's none with the id.
    std::string Describe(uint16_t id) const;

private:
    struct Mismatch
    {
        uint32_t count = 0;
        uint16_t read = 0, size = 0;
        bool overrun = false;
        std::string example;
    };
    // The entity of the section's class: an instance of the script server class the class
    // registrators gave it, else of the engine class (MakeEngineServerObject); a plain dynamic
    // object (generic) for an engine class not ported. False with the reason if the section has no class.
    bool Make(const std::string& section, Entry& entry, bool allowGeneric, std::string& error);
    // One spawn point's entity, made and read from its packet (not registered); nullptr if it can't be.
    ServerDynamicObject* Spawn(const SpawnVertex& vertex, uint16_t id);
    uint16_t NextId() const;

    Engine& engine;
    std::map<uint16_t, Entry> objects;
    std::map<uint16_t, std::vector<std::string>> infos;
    float switchDistance = 150.0f;
    uint16_t spawnVersion = 128, spawnScriptVersion = 12; // the spawn file's, given to created objects
    std::map<std::string, uint32_t> classCounts;          // by ClassName()
    std::map<std::string, Mismatch> mismatches;           // by ClassName()
    std::map<std::string, uint32_t> unknownClasses;       // engine clsid text -> objects
    uint32_t fromSpawnFile = 0, scriptClassCount = 0, engineClassCount = 0, created = 0, failed = 0;
};
} // namespace noolith::script
