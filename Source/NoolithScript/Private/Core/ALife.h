#pragma once

// The A-Life simulator (OpenXRay xrGame/alife_*: CALifeSimulator and its registries), the parts
// ported so far (ScriptALife.cpp): the objects of a new game made from all.spawn as X-Ray makes
// them (each from its class's STATE_Read, a script class's own override included), registered
// (on_before_register, on_register), the story objects, alife():create and release, and the
// scheduler calling the smart terrains', squads' and offline creatures' update. The server
// entities are in ServerObjects.h.

#include "LuaInclude.h"
#include "NoolithData/Game/Characters.h"
#include "NoolithData/Game/LevelWalker.h"
#include "ScriptMath.h"
#include "ServerObjects.h"

#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace noolith::game
{
class AllSpawn;
}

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

    // F_entity_Create: a server object of the section's class (its script server class, else the
    // engine's own), not registered. Empty if the section has no class the simulator knows.
    luabind::object CreateEntity(const std::string& section);
    // A server object of the section's class with an id and name, in the registry (the actor's when there's no all.spawn).
    ServerDynamicObject* Create(const std::string& section, uint16_t id, const std::string& nameReplace);
    // register_object then on_spawn (the actor's when there's no all.spawn).
    bool Register(ServerDynamicObject* object);

    // CALifeUpdateManager::new_game: the objects of all.spawn spawned, registered, then each one's
    // on_register. False if there's no all.spawn (the error says why).
    bool NewGame(const game::AllSpawn& spawn, std::string& error);
    bool HasSpawn() const { return spawned; }

    // CALifeSimulatorBase::spawn_item: alife():create(section, position, level vertex, game vertex[, parent]).
    ServerDynamicObject* SpawnItem(const std::string& section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
        uint16_t parent, bool registration = true);
    // CALifeSimulatorBase::register_object: on_before_register, the registries, on_register (unless a new game is being made).
    void RegisterObject(ServerDynamicObject* object);
    // spawn_supplies: what a new object starts with, as its children: a person's or trader's PDA
    // and their character's supplies (unless their spawn data forbids them), then the [spawn]
    // items of the object's own spawn data. The actor's are the player's own (game::Actor).
    void SpawnSupplies(ServerDynamicObject* object);
    // An item changes hands (GE_TRADE_SELL and GE_TRADE_BUY, GE_OWNERSHIP_REJECT): out of its
    // owner's children into the new owner's; 0xFFFF: nobody's, lying where its owner stood.
    void MoveItem(ServerDynamicObject* item, uint16_t newParent);
    void SpawnSuppliesFrom(ServerDynamicObject* object, const std::string& iniText);
    // CALifeSimulatorBase::release: on_unregister, out of the registries; its children with it.
    void Release(ServerDynamicObject* object);
    // A squad's member came or went (cse_alife_online_offline_group:register_member / unregister_member).
    void OnGroupMember(ServerOnlineOfflineGroup* group, uint16_t member, bool added);
    // CALifeSimulatorBase::on_death: a creature died on the level (killer 0xFFFF: none). Its
    // on_death (the scripts' se_stalker:on_death: its smart terrain and squad hear of it), then out
    // of its squad.
    void Died(uint16_t id, uint16_t killer);

    // One frame of the simulator: objects switch online and offline around the actor (a squad
    // with all its members); the scheduler calls update on the next few of the smart terrains, the
    // offline squads and the offline creatures.
    void Update(uint32_t deltaMs);
    // The online objects the host shows (people and monsters now): called as they come and go.
    std::function<void(ServerDynamicObject*, bool online)> onSwitch;
    // The online people and monsters on the level: each walks the level graph to where its smart
    // terrain's job is (its smart terrain's task, else its squad's), as their logic would send them
    // (until the level objects and their schemes are ported), and stands there.
    struct OnlinePose
    {
        uint16_t id;
        Fvector position;
        float heading;    // X-Ray's yaw (radians)
        uint8_t movement; // 0 standing, 1 walking, 2 running
    };
    template <typename Fn>
    void ForEachOnlinePose(Fn fn) const
    {
        for (const auto& [id, c] : onlineCreatures)
            if (c.placed)
            {
                OnlinePose pose{id, Fvector().set(c.walker.Position()[0], c.walker.Position()[1], c.walker.Position()[2]), c.walker.Heading(),
                    static_cast<uint8_t>(c.walker.Moving() ? (c.running ? 2 : 1) : 0)};
                fn(pose);
            }
    }

    // The game's clock (ms since 1 January of year 1).
    uint64_t GameTime() const;
    // CALifeMonsterDetailPathManager::target and update: an offline creature or squad on its way
    // along the game graph to the task (none: it stays), through the vertices its terrain masks
    // allow, at its going speed (the current level's on the actor's level) in real time.
    void MoveOffline(ServerALifeObject& object, GraphMovement& movement, const SmartTerrainTask* task, float goingSpeed,
        float levelGoingSpeed, const std::vector<TerrainMask>& terrain);

    // The object's level and game vertices from its position on the current level (when it has none yet).
    void PlaceOnGraphs(ServerALifeObject* object) const;
    // CScriptGameObject::set_npc_position: an online person or monster put down at a point of the
    // level (on the level graph's ground), its walk starting again from there.
    void Teleport(uint16_t id, const Fvector& position);

    // CGameGraph's levels: a level's name by its id ("" if none), and the id of a name (0xFF if none).
    const char* LevelName(int levelId) const;
    int LevelId(const char* name) const;
    // The level of a game vertex (0xFF if none).
    int LevelOfVertex(uint16_t gameVertex) const;

    ServerDynamicObject* Actor() const { return Object(0); }
    ServerDynamicObject* Object(uint16_t id) const;
    ServerDynamicObject* ObjectByName(const char* name) const;
    ServerDynamicObject* StoryObject(uint32_t storyId) const;
    uint16_t SpawnIdOf(uint32_t spawnStoryId) const;
    // The object as the scripts hold it (its script class instance); nil if none.
    luabind::object ScriptObject(uint16_t id) const;
    template <typename Fn>
    void ForEach(Fn fn) const
    {
        for (const auto& [id, entry] : objects)
            fn(entry.pointer);
    }
    size_t ObjectCount() const { return objects.size(); }

    // Info portions an object knows (actor: what has happened in the game).
    bool HasInfo(uint16_t id, const char* info) const;
    void GiveInfo(uint16_t id, const char* info);
    void DisableInfo(uint16_t id, const char* info);
    // A trigger zone the scripts run: a plain space restrictor bound to bind_restrictor (their logic
    // gives tasks, teleports, plays cutscenes). They come onto the level with it, as level objects.
    bool IsScriptZone(const ServerDynamicObject* object);
    // The ones it knows, in the order it came to know them; nullptr if none.
    const std::vector<std::string>* KnownInfos(uint16_t id) const
    {
        const auto it = infos.find(id);
        return it != infos.end() ? &it->second : nullptr;
    }

    // The specific characters and communities (read when first needed).
    const game::CharacterLibrary& Characters();
    const game::Communities& CommunityTable();
    game::Communities& MutableCommunityTable() { CommunityTable(); return communities; }
    // CSE_ALifeTraderAbstract::specific_character: a trader without one gets its profile's (and
    // with it its model, community, rank, reputation, icon and name).
    void ResolveSpecificCharacter(ServerTraderAbstract* trader, ServerAbstract* object);

    // RELATION_REGISTRY: personal goodwill (from -> to), a community's goodwill toward someone.
    int Goodwill(uint16_t from, uint16_t to) const;
    void SetGoodwill(uint16_t from, uint16_t to, int goodwill);
    // RELATION_REGISTRY::ClearRelations: forgets this one's personal goodwill toward everyone.
    void ClearRelations(uint16_t from);
    int CommunityGoodwill(int community, uint16_t to) const;
    void SetCommunityGoodwill(int community, uint16_t to, int goodwill);
    int GeneralGoodwill(uint16_t from, uint16_t to);
    int CommunityOf(uint16_t id) const;

    float SwitchDistance() const { return switchDistance; }
    void SwitchDistance(float distance) { switchDistance = distance; }
    void ObjectsPerUpdate(uint32_t count) { objectsPerUpdate = count ? count : 1; }

private:
    struct Entry
    {
        luabind::object script;
        ServerDynamicObject* pointer = nullptr;
    };
    uint16_t NewId();
    void FreeId(uint16_t id);
    void Adopt(luabind::object instance, ServerDynamicObject* object);
    bool Schedulable(const ServerDynamicObject* object) const;
    void TrySwitch(ServerDynamicObject* object, const Fvector& actor, int actorLevel);
    void SwitchOnline(ServerDynamicObject* object);
    void SwitchOffline(ServerDynamicObject* object);
    // An object came onto the level or left it: the online creatures, then the host's onSwitch.
    void Notify(ServerDynamicObject* object, bool online);
    // The online creatures' walk this frame.
    void UpdateOnline(uint32_t deltaMs);
    // Where a creature's logic sends it: its smart terrain's task for it, else its squad's.
    const SmartTerrainTask* TaskOf(ServerMonsterAbstract* monster);
    // The objects that switch by themselves: people and monsters out of squads, and the squads.
    const std::vector<uint16_t>& Switchables();

    Engine& engine;
    std::map<uint16_t, Entry> objects;
    std::map<uint32_t, uint16_t> stories;      // story id -> object
    std::map<uint32_t, uint16_t> spawnStories; // spawn story id -> spawn id
    std::map<uint16_t, std::vector<std::string>> infos;
    std::vector<bool> usedIds;
    float switchDistance = 150.0f;
    float switchFactor = 0.1f;
    float timeFactor = 10.0f; // alife.ltx time_factor (normal_time_factor)
    uint32_t objectsPerUpdate = 10;
    uint16_t scheduleCursor = 0;
    std::vector<uint16_t> switchables;
    std::map<std::string, bool> scriptZoneSections; // a section's script_binding is the trigger zones' (bind_restrictor)
    bool switchablesDirty = true;
    struct OnlineCreature
    {
        game::LevelWalker walker;
        bool placed = false;
        bool running = false;
        uint32_t nextThink = 0; // onlineClock
        uint32_t targetVertex = 0xFFFFFFFFu;
        float walkSpeed = 1.1f, runSpeed = 3.0f;
    };
    std::map<uint16_t, OnlineCreature> onlineCreatures;
    uint32_t onlineClock = 0;
    bool canRegister = true;
    bool spawned = false;
    game::CharacterLibrary characters;
    game::Communities communities;
    bool charactersLoaded = false, communitiesLoaded = false;
    std::map<std::string, int> takenCharacters;
    std::map<std::pair<uint16_t, uint16_t>, int> personalGoodwill;
    std::map<std::pair<int, uint16_t>, int> communityGoodwill;
    int personalLimits[2] = {-3000, 1000}, communityLimits[2] = {-3000, 1000};
    uint32_t randomState = 0x1234567u;
};
} // namespace noolith::script
