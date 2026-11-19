#pragma once

// The server entities (OpenXRay xrServerEntities: the CSE_* classes) as the simulator and the
// scripts use them: each class's fields, its STATE_Read and UPDATE_Read by packet version (as
// xrServer_Objects*.cpp read them), and the virtual functions the scripts' server classes
// (se_stalker, se_smart_terrain, sim_squad_scripted, ...) override. The scripts' net_packet is
// NetPacket. Exported to Lua in ScriptServerObjects.cpp.

#include "ScriptMath.h"

#include <array>
#include <cstdint>
#include <cstring>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::script
{
class ALifeSimulator;
class ServerMonsterAbstract;

// What the server objects' constructors read (X-Ray's pSettings and its config files), set by the engine.
struct ServerConfig
{
    Ini* system = nullptr;
    // A config file's text ("misc\\smart_terrain.ltx", relative to the configs folder).
    std::function<bool(const std::string& file, std::string& text)> readConfig;
    // A patrol path's point: its game and level vertices and position.
    std::function<void(const std::string& path, uint32_t point, uint16_t& gameVertex, uint32_t& levelVertex, Fvector& position)> patrolPoint;
    // Where a level vertex is (on the current level), else its game vertex's point.
    std::function<void(uint16_t gameVertex, uint32_t levelVertex, Fvector& position)> vertexPosition;
};
ServerConfig& CurrentServerConfig();

// NET_Packet: bytes written and read back; reading past the end gives zeros (and sets failed).
class NetPacket
{
public:
    NetPacket() = default;
    explicit NetPacket(std::vector<uint8_t> bytes) : data(std::move(bytes)) {}

    template <typename T>
    T Get()
    {
        T value{};
        if (readPos + sizeof(T) > data.size())
        {
            failed = true;
            readPos = data.size();
            return value;
        }
        std::memcpy(&value, data.data() + readPos, sizeof(T));
        readPos += sizeof(T);
        return value;
    }
    template <typename T>
    void Put(const T& value)
    {
        const size_t at = data.size();
        data.resize(at + sizeof(T));
        std::memcpy(data.data() + at, &value, sizeof(T));
    }

    // Reads
    uint8_t r_u8() { return Get<uint8_t>(); }
    int8_t r_s8() { return Get<int8_t>(); }
    uint16_t r_u16() { return Get<uint16_t>(); }
    int16_t r_s16() { return Get<int16_t>(); }
    uint32_t r_u32() { return Get<uint32_t>(); }
    int32_t r_s32() { return Get<int32_t>(); }
    uint64_t r_u64() { return Get<uint64_t>(); }
    int64_t r_s64() { return Get<int64_t>(); }
    float r_float() { return Get<float>(); }
    bool r_bool() { return r_u8() != 0; }
    Fvector r_vec3();
    void r_vec3(Fvector& out) { out = r_vec3(); }
    std::string r_stringZ();
    // For the scripts (luabind passes C strings): the string read, kept until the next one.
    const char* r_stringZ_script()
    {
        lastString = r_stringZ();
        return lastString.c_str();
    }
    float r_float_q16(float min, float max);
    float r_float_q8(float min, float max);
    float r_angle16();
    float r_angle8();
    Fvector r_dir();
    Fvector r_sdir();
    void r_skip(size_t bytes);
    bool r_eof() const { return readPos >= data.size(); }
    uint32_t r_tell() const { return static_cast<uint32_t>(readPos); }
    void r_seek(uint32_t pos) { readPos = pos <= data.size() ? pos : data.size(); }
    uint32_t r_elapsed() const { return static_cast<uint32_t>(data.size() - readPos); }
    void r_advance(uint32_t bytes) { r_skip(bytes); }
    uint16_t r_begin();

    // Writes
    void w_begin(uint16_t type);
    void w_u8(uint8_t v) { Put(v); }
    void w_s8(int8_t v) { Put(v); }
    void w_u16(uint16_t v) { Put(v); }
    void w_s16(int16_t v) { Put(v); }
    void w_u32(uint32_t v) { Put(v); }
    void w_s32(int32_t v) { Put(v); }
    void w_u64(uint64_t v) { Put(v); }
    void w_s64(int64_t v) { Put(v); }
    void w_float(float v) { Put(v); }
    void w_bool(bool v) { w_u8(v ? 1 : 0); }
    void w_vec3(const Fvector& v);
    void w_stringZ(const char* text);
    void w_float_q16(float v, float min, float max);
    void w_float_q8(float v, float min, float max);
    void w_angle16(float v);
    void w_angle8(float v);
    void w_dir(const Fvector& v);
    void w_sdir(const Fvector& v);
    uint32_t w_tell() const { return static_cast<uint32_t>(data.size()); }
    void w_chunk_open8(uint32_t& position);
    void w_chunk_close8(uint32_t position);
    void w_chunk_open16(uint32_t& position);
    void w_chunk_close16(uint32_t position);

    std::vector<uint8_t> data;
    size_t readPos = 0;
    bool failed = false;
    std::string lastString;
};

// CALifeSmartTerrainTask: where a smart terrain sends a creature (a game and level vertex).
class SmartTerrainTask
{
public:
    SmartTerrainTask(uint16_t gameVertex, uint32_t levelVertex) : gameVertexId(gameVertex), levelVertexId(levelVertex) {}
    SmartTerrainTask(const char* patrolPath, uint32_t point);
    explicit SmartTerrainTask(const char* patrolPath) : SmartTerrainTask(patrolPath, 0) {}
    uint16_t game_vertex_id() const { return gameVertexId; }
    uint32_t level_vertex_id() const { return levelVertexId; }
    // CALifeSmartTerrainTask::position: the patrol point's, else the level vertex's (on the
    // current level) or the game vertex's.
    Fvector position() const;

    uint16_t gameVertexId = 0xFFFF;
    uint32_t levelVertexId = 0xFFFFFFFFu;
    Fvector taskPosition;
    std::string patrol;
    uint32_t patrolPoint = 0;
};

// GameGraph::STerrainPlace: the location types a creature or squad may go through (255: any).
using TerrainMask = std::array<uint8_t, 4>;
// setup_location_types_line: "255,255,255,1" (groups of four numbers; none: anywhere).
void AddTerrainMasks(std::vector<TerrainMask>& masks, const std::string& line);

// CALifeMonsterDetailPathManager: an offline creature's or squad's way along the game graph to
// where its smart terrain sends it.
struct GraphMovement
{
    uint16_t targetGameVertex = 0xFFFF;
    uint32_t targetLevelVertex = 0xFFFFFFFFu;
    Fvector targetPosition;
    std::vector<uint16_t> path; // the vertices still to go through, the last one where it is now
    float walked = 0.0f;        // metres along the edge it's on
    uint64_t lastUpdate = 0;    // game time
};

// CSE_Abstract, with every virtual function a script server class can override (so one wrapper
// serves every class; each class exports the ones X-Ray's does).
class ServerAbstract
{
public:
    explicit ServerAbstract(const char* section);
    virtual ~ServerAbstract();

    // CSE_Abstract
    virtual void STATE_Read(NetPacket& packet, uint16_t size);
    virtual void STATE_Write(NetPacket& packet);
    virtual void UPDATE_Read(NetPacket& packet);
    virtual void UPDATE_Write(NetPacket& packet);
    virtual ServerAbstract* init() { return this; }
    // CSE_ALifeObject
    virtual bool used_ai_locations() const { return true; }
    virtual bool can_save() const { return true; }
    virtual bool can_switch_online() const { return true; }
    virtual bool can_switch_offline() const { return true; }
    virtual bool interactive() const { return true; }
    // CSE_ALifeDynamicObject
    virtual void on_spawn() {}
    virtual void on_before_register() {}
    virtual void on_register() {}
    virtual void on_unregister() {}
    virtual bool keep_saved_data_anyway() const { return false; }
    virtual void switch_online() {}
    virtual void switch_offline() {}
    // CSE_ALifeSchedulable (smart zones, groups, monsters)
    virtual void update() {}
    // CSE_ALifeCreatureAbstract
    virtual uint8_t g_team() { return 0; }
    virtual uint8_t g_squad() { return 0; }
    virtual uint8_t g_group() { return 0; }
    virtual void on_death(ServerAbstract* killer) { (void)killer; }
    // CSE_ALifeSmartZone
    virtual void smart_touch(ServerMonsterAbstract* monster) { (void)monster; }
    virtual bool enabled(ServerMonsterAbstract* monster) const { (void)monster; return false; }
    virtual float suitable(ServerMonsterAbstract* monster) const { (void)monster; return 0.0f; }
    virtual void register_npc(ServerMonsterAbstract* monster) { (void)monster; }
    virtual void unregister_npc(ServerMonsterAbstract* monster) { (void)monster; }
    virtual SmartTerrainTask* task(ServerMonsterAbstract* monster) { (void)monster; return nullptr; }
    virtual float detect_probability() { return 0.0f; }
    // CSE_ALifeOnlineOfflineGroup
    virtual SmartTerrainTask* get_current_task() { return nullptr; }
    // CSE_ALifeInventoryItem
    virtual bool bfUseful() { return true; }

    int clsid() const { return scriptClsid; }
    const char* name() const { return nameReplace.c_str(); }
    const char* section_name() const { return sectionName.c_str(); }
    // The object's custom data (its ini text) as an ini_file, made when first asked for.
    void* SpawnIniCache() const { return spawnIni.get(); }

    uint16_t id = 0xFFFF;
    uint16_t parentId = 0xFFFF;
    uint16_t phantomId = 0xFFFF;
    uint16_t scriptVersion = 0;
    uint16_t version = 0; // m_wVersion: the packet's
    uint16_t spawnId = 0xFFFF;
    uint16_t respawnTime = 0;
    uint16_t spawnFlags = 0; // s_flags
    uint8_t rp = 0xFE;
    Fvector position;
    Fvector angle;
    std::string sectionName; // s_name
    std::string nameReplace; // s_name_replace
    std::string customData;  // m_ini_string
    std::vector<uint8_t> clientData;
    int scriptClsid = -1;
    uint64_t classId = 0; // m_tClassID
    std::shared_ptr<void> spawnIni; // the ini_file made from customData (a luabind object)
};

// CSE_ALifeObject
class ServerALifeObject : public ServerAbstract
{
public:
    enum Flags : uint32_t
    {
        UseSwitches = 1u << 0,
        SwitchOnline = 1u << 1,
        SwitchOffline = 1u << 2,
        Interactive = 1u << 3,
        VisibleForAI = 1u << 4,
        UsefulForAI = 1u << 5,
        OfflineNoMove = 1u << 6,
        UsedAILocations = 1u << 7,
        GroupBehaviour = 1u << 8,
        CanSave = 1u << 9,
        VisibleForMap = 1u << 10,
        UseSmartTerrains = 1u << 11,
        CheckForSeparator = 1u << 12,
    };

    explicit ServerALifeObject(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void STATE_Write(NetPacket& packet) override;

    bool used_ai_locations() const override { return (flags & UsedAILocations) != 0; }
    bool can_save() const override { return (flags & CanSave) != 0; }
    bool can_switch_online() const override { return (flags & SwitchOnline) != 0; }
    bool can_switch_offline() const override { return (flags & SwitchOffline) != 0; }
    bool interactive() const override { return (flags & Interactive) != 0; }
    void set_switch_online(bool value) { SetFlag(SwitchOnline, value); }
    void set_switch_offline(bool value) { SetFlag(SwitchOffline, value); }
    void use_ai_locations(bool value) { SetFlag(UsedAILocations, value); }
    void set_interactive(bool value) { SetFlag(Interactive, value); }
    bool move_offline() const { return (flags & OfflineNoMove) == 0; }
    void move_offline(bool value) { SetFlag(OfflineNoMove, !value); }
    bool visible_for_map() const { return (flags & VisibleForMap) != 0; }
    void visible_for_map(bool value) { SetFlag(VisibleForMap, value); }
    void SetFlag(uint32_t flag, bool value) { flags = value ? (flags | flag) : (flags & ~flag); }

    bool online = false;
    uint16_t gameVertexId = 0xFFFF; // m_tGraphID
    float distance = 0.0f;
    bool directControl = true;
    uint32_t levelVertexId = 0xFFFFFFFFu; // m_tNodeID
    uint32_t flags = 0xFFFFFFFFu & ~OfflineNoMove;
    uint32_t storyId = 0xFFFFFFFFu;
    uint32_t spawnStoryId = 0xFFFFFFFFu;
    ALifeSimulator* simulator = nullptr;
};

// CSE_ALifeDynamicObject
class ServerDynamicObject : public ServerALifeObject
{
public:
    explicit ServerDynamicObject(const char* section) : ServerALifeObject(section) {}

    uint64_t switchTime = 0; // m_tTimeID
    uint32_t switchCounter = 0xFFFFFFFFu;
    std::vector<uint16_t> children;
};

// CSE_ALifeDynamicObjectVisual (and CSE_Visual)
class ServerDynamicObjectVisual : public ServerDynamicObject
{
public:
    explicit ServerDynamicObjectVisual(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void ReadVisual(NetPacket& packet);

    std::string visualName;
    std::string startupAnimation;
    uint8_t visualFlags = 0;
};

// CSE_PHSkeleton, for the classes that have it.
struct ServerSkeleton
{
    void Read(NetPacket& packet, ServerDynamicObjectVisual& visual);
    uint8_t skeletonFlags = 0;
    uint16_t sourceId = 0xFFFF;
};

// CSE_Shape
struct ServerShape
{
    struct Shape
    {
        uint8_t type = 0; // 0 sphere, 1 box
        float sphere[4] = {0, 0, 0, 1};
        float box[12] = {1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0};
    };
    void ReadShapes(NetPacket& packet);
    std::vector<Shape> shapes;
};

// CSE_ALifeCreatureAbstract
class ServerCreatureAbstract : public ServerDynamicObjectVisual
{
public:
    explicit ServerCreatureAbstract(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void UPDATE_Read(NetPacket& packet) override;
    uint8_t g_team() override { return team; }
    uint8_t g_squad() override { return squad; }
    uint8_t g_group() override { return group; }
    float get_health() const { return health; }
    bool alive() const { return health > 0.0f; }
    // A dead one doesn't go offline (its body stays on the level).
    bool can_switch_offline() const override;
    // When it died (game time); its health below zero.
    void on_death(ServerAbstract* killer) override;

    uint8_t team = 0, squad = 0, group = 0;
    float health = 1.0f;
    std::vector<uint16_t> dynamicOutRestrictions, dynamicInRestrictions;
    uint16_t killerId = 0xFFFF;
    uint64_t gameDeathTime = 0;
    Fvector torso; // o_torso: yaw, pitch, roll as x, y, z
};

// CSE_ALifeTraderAbstract
class ServerTraderAbstract
{
public:
    virtual ~ServerTraderAbstract() = default;
    // CSE_ALifeTraderAbstract's constructor: money and the character profile from the section.
    void InitTrader(const std::string& section);
    void ReadTrader(NetPacket& packet, uint16_t version);
    int community() const { return communityIndex; }
    const char* profile_name() const { return characterProfile.c_str(); }
    void set_profile_name(const char* name) { characterProfile = name ? name : ""; }
    const char* character_name() const { return characterName.c_str(); }
    void set_character_name(const char* name) { characterName = name ? name : ""; }
    int rank() const { return traderRank; }
    void set_rank(int value) { traderRank = value; }
    int reputation() const { return traderReputation; }
    const char* character_icon() const { return characterIcon.c_str(); }

    uint32_t money = 0;
    std::string specificCharacter;
    uint32_t traderFlags = 0;
    std::string characterProfile;
    int communityIndex = -1;                 // NO_COMMUNITY_INDEX until its specific character says
    int traderRank = -2147483647;            // NO_RANK
    int traderReputation = -2147483647;      // NO_REPUTATION
    std::string characterName;
    std::string characterIcon;
    bool deadBodyCanTake = true, deadBodyClosed = false;
};

// CALifeMonsterBrain (and CALifeHumanBrain): what the offline creature decides; the scripts turn
// off its own choice of smart terrains.
class MonsterBrain
{
public:
    virtual ~MonsterBrain() = default;
    void can_choose_alife_tasks(bool value) { canChooseTasks = value; }
    bool CanChooseAlifeTasks() const { return canChooseTasks; }
    void update() {}
    bool canChooseTasks = true;
};
class HumanBrain : public MonsterBrain
{
};

// CSE_ALifeMonsterAbstract
class ServerMonsterAbstract : public ServerCreatureAbstract
{
public:
    MonsterBrain* brain() { return &monsterBrain; }
    explicit ServerMonsterAbstract(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void UPDATE_Read(NetPacket& packet) override;
    uint16_t smart_terrain_id() const { return smartTerrainId; }
    void clear_smart_terrain() { smartTerrainId = 0xFFFF; }
    uint16_t group_id() const { return groupId; }
    void kill() { health = 0.0f; }
    bool has_detector() const { return false; }
    float travel_speed() const { return travelSpeed; }
    void travel_speed(float value) { travelSpeed = value; }
    float current_level_travel_speed() const { return levelTravelSpeed; }
    void current_level_travel_speed(float value) { levelTravelSpeed = value; }
    void smart_terrain_task_activate() { taskActive = true; }
    void smart_terrain_task_deactivate() { taskActive = false; }
    // Rank (the section's rank line); a person's rank() is its trader part's instead.
    int monster_rank() const { return monsterRank; }
    // Out of its squad as it goes.
    void on_unregister() override;
    // CSE_ALifeMonsterAbstract::update with CALifeMonsterBrain::update: offline, it goes where its
    // smart terrain's task says along the game graph.
    void update() override;

    std::string outSpaceRestrictors, inSpaceRestrictors;
    uint16_t smartTerrainId = 0xFFFF;
    bool taskReached = false;
    bool taskActive = false;
    uint16_t nextGraphId = 0xFFFF, prevGraphId = 0xFFFF;
    float distanceFromPoint = 0.0f, distanceToPoint = 0.0f;
    uint16_t groupId = 0xFFFF;
    // going_speed and current_level_going_speed (m/s, on the actor's level).
    float travelSpeed = 1.0f, levelTravelSpeed = 1.0f;
    int monsterRank = 0; // rank
    std::vector<TerrainMask> terrain; // terrain
    GraphMovement movement;
    MonsterBrain monsterBrain;
};

// CSE_ALifeHumanAbstract (the trader's fields come first in its packet)
class ServerHumanAbstract : public ServerMonsterAbstract, public ServerTraderAbstract
{
public:
    explicit ServerHumanAbstract(const char* section);
    HumanBrain* human_brain() { return &humanBrain; }
    HumanBrain humanBrain;
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void UPDATE_Read(NetPacket& packet) override;
};

// CSE_ALifeHumanStalker
class ServerHumanStalker : public ServerHumanAbstract
{
public:
    explicit ServerHumanStalker(const char* section) : ServerHumanAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void UPDATE_Read(NetPacket& packet) override;
    ServerSkeleton skeleton;
    std::string startDialog;
};

// CSE_ALifeTrader
class ServerTrader : public ServerDynamicObjectVisual, public ServerTraderAbstract
{
public:
    explicit ServerTrader(const char* section) : ServerDynamicObjectVisual(section) { InitTrader(sectionName); }
    void STATE_Read(NetPacket& packet, uint16_t size) override;
};

// CSE_ALifeMonsterBase
class ServerMonsterBase : public ServerMonsterAbstract
{
public:
    explicit ServerMonsterBase(const char* section) : ServerMonsterAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    ServerSkeleton skeleton;
    uint16_t specObjectId = 0xFFFF;
};

// CSE_ALifeCreatureActor
class ServerCreatureActor : public ServerCreatureAbstract, public ServerTraderAbstract
{
public:
    explicit ServerCreatureActor(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void UPDATE_Read(NetPacket& packet) override;
    bool can_switch_online() const override { return true; }
    bool can_switch_offline() const override { return false; }
    ServerSkeleton skeleton;
    uint16_t holderId = 0xFFFF;
};

// CSE_ALifeCreatureCrow, CSE_ALifeCreaturePhantom, CSE_ALifePsyDogPhantom, CSE_ALifeMonsterRat: no fields of their own here.
class ServerCreatureCrow : public ServerCreatureAbstract
{
public:
    explicit ServerCreatureCrow(const char* section) : ServerCreatureAbstract(section) {}
    bool used_ai_locations() const override { return false; }
};

// CSE_ALifeSpaceRestrictor
class ServerSpaceRestrictor : public ServerDynamicObject, public ServerShape
{
public:
    explicit ServerSpaceRestrictor(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    bool used_ai_locations() const override { return false; }
    uint8_t restrictorType = 3; // eRestrictorTypeNone
};

// CSE_ALifeSmartZone
class ServerSmartZone : public ServerSpaceRestrictor
{
public:
    explicit ServerSmartZone(const char* section) : ServerSpaceRestrictor(section) {}
};

// CSE_ALifeLevelChanger
class ServerLevelChanger : public ServerSpaceRestrictor
{
public:
    explicit ServerLevelChanger(const char* section) : ServerSpaceRestrictor(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    uint16_t nextGraphId = 0xFFFF;
    uint32_t nextNodeId = 0xFFFFFFFFu;
    Fvector nextPosition, nextAngles;
    std::string levelToChange, levelPointToChange;
    bool silentMode = false;
};

// CSE_ALifeCustomZone, CSE_ALifeAnomalousZone, CSE_ALifeZoneVisual, CSE_ALifeTorridZone
class ServerCustomZone : public ServerSpaceRestrictor
{
public:
    explicit ServerCustomZone(const char* section) : ServerSpaceRestrictor(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    float maxPower = 0.0f;
    uint32_t ownerId = 0xFFFFFFFFu;
    uint32_t enabledTime = 0, disabledTime = 0, startTimeShift = 0;
};

class ServerAnomalousZone : public ServerCustomZone
{
public:
    explicit ServerAnomalousZone(const char* section) : ServerCustomZone(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    float offlineInteractiveRadius = 30.0f;
    uint16_t artefactSpawnCount = 32;
    uint32_t artefactPositionOffset = 0;
};

class ServerZoneVisual : public ServerAnomalousZone
{
public:
    explicit ServerZoneVisual(const char* section) : ServerAnomalousZone(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    std::string visualName, startupAnimation, attackAnimation;
};

class ServerTorridZone : public ServerCustomZone
{
public:
    explicit ServerTorridZone(const char* section) : ServerCustomZone(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    std::string motionName;
};

// CSE_ALifeOnlineOfflineGroup
class ServerOnlineOfflineGroup : public ServerDynamicObject
{
public:
    explicit ServerOnlineOfflineGroup(const char* section) : ServerDynamicObject(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void register_member(uint16_t memberId);
    void unregister_member(uint16_t memberId);
    uint16_t commander_id() const { return members.empty() ? 0xFFFF : members.front(); }
    uint32_t npc_count() const { return static_cast<uint32_t>(members.size()); }
    void clear_location_types() { terrain.clear(); }
    void add_location_type(const char* mask) { AddTerrainMasks(terrain, mask ? mask : ""); }
    void force_change_position(const Fvector& where) { position = where; }
    void force_change_game_vertex_id(uint16_t vertex) { gameVertexId = vertex; }
    // CSE_ALifeOnlineOfflineGroup::update with CALifeOnlineOfflineGroupBrain: offline, the squad
    // goes where its current task says along the game graph, its members with it.
    void update() override;

    std::vector<uint16_t> members;
    std::vector<TerrainMask> terrain;            // its location types (the scripts' smart_terrain_masks.ltx)
    float goingSpeed = 1.0f, levelGoingSpeed = 1.0f; // its first member's
    GraphMovement movement;
};

// CSE_SmartCover
class ServerSmartCover : public ServerDynamicObject, public ServerShape
{
public:
    explicit ServerSmartCover(const char* section) : ServerDynamicObject(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* description() const { return coverDescription.c_str(); }
    bool used_ai_locations() const override { return false; }
    std::string coverDescription;
    float holdPositionTime = 0.0f, enterMinEnemyDistance = 0.0f, exitMinEnemyDistance = 0.0f;
    bool isCombatCover = false, canFire = false;
    // set_available_loopholes: the loopholes the scripts allow, by name (se_smart_cover's table).
    std::vector<std::pair<std::string, bool>> availableLoopholes;
};

// Level objects
class ServerObjectPhysic : public ServerDynamicObjectVisual
{
public:
    explicit ServerObjectPhysic(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    ServerSkeleton skeleton;
    uint32_t type = 0;
    float mass = 10.0f;
    std::string fixedBones;
};

class ServerHangingLamp : public ServerDynamicObjectVisual
{
public:
    explicit ServerHangingLamp(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    ServerSkeleton skeleton;
    uint32_t color = 0xFFFFFFFFu;
    float brightness = 1.0f, range = 10.0f, health = 1.0f;
    std::string colorAnimator, fixedBones;
    uint16_t lampFlags = 0;
};

class ServerHelicopter : public ServerDynamicObjectVisual
{
public:
    explicit ServerHelicopter(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    bool used_ai_locations() const override { return false; }
    ServerSkeleton skeleton;
    std::string motionName, engineSound;
};

// CSE_ALifeCar (Shadow of Chernobyl's cars: se_car derives from it).
class ServerCar : public ServerDynamicObjectVisual
{
public:
    explicit ServerCar(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool used_ai_locations() const override { return false; }
    ServerSkeleton skeleton;
    float health = 1.0f;
};

class ServerInventoryBox : public ServerDynamicObjectVisual
{
public:
    explicit ServerInventoryBox(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool canTake = true, closed = false;
    std::string tipText = "inventory_box_use";
};

class ServerObjectBreakable : public ServerDynamicObjectVisual
{
public:
    explicit ServerObjectBreakable(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    float health = 1.0f;
};

class ServerObjectClimable : public ServerDynamicObject, public ServerShape
{
public:
    explicit ServerObjectClimable(const char* section) : ServerDynamicObject(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool can_switch_offline() const override { return false; }
    bool used_ai_locations() const override { return false; }
    std::string material;
};

// Items: CSE_ALifeItem (with CSE_ALifeInventoryItem) and the kinds of item.
class ServerItem : public ServerDynamicObjectVisual
{
public:
    explicit ServerItem(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    bool has_upgrade(const char* upgrade) const;
    void add_upgrade(const char* upgrade);
    bool attached() const { return parentId != 0xFFFF; }

    float condition = 1.0f;
    std::vector<std::string> upgrades;
};

class ServerItemWeapon : public ServerItem
{
public:
    explicit ServerItemWeapon(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    void set_ammo_elapsed(uint16_t count) { ammoElapsed = count; }
    uint16_t get_ammo_elapsed() const { return ammoElapsed; }
    uint16_t get_ammo_magsize() const { return magazineSize; }
    void clone_addons(ServerItemWeapon* other)
    {
        if (other)
            addonFlags = other->addonFlags;
    }

    uint16_t ammoCurrent = 0, ammoElapsed = 0, magazineSize = 0;
    uint8_t weaponState = 0, addonFlags = 0, ammoType = 0, grenadesElapsed = 0;
};

class ServerItemAmmo : public ServerItem
{
public:
    explicit ServerItemAmmo(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    uint16_t ammoLeft = 0;
};

class ServerItemPda : public ServerItem
{
public:
    explicit ServerItemPda(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    uint16_t originalOwner = 0xFFFF;
    std::string specificCharacter, infoPortion;
};

class ServerItemDocument : public ServerItem
{
public:
    explicit ServerItemDocument(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    std::string document;
};

class ServerItemTorch : public ServerItem
{
public:
    explicit ServerItemTorch(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
};

// The kinds of item with nothing more in their state (each its own class for the scripts).
#define NOOLITH_SERVER_KIND(Name, Base)                      \
    class Name : public Base                                  \
    {                                                         \
    public:                                                   \
        explicit Name(const char* section) : Base(section) {} \
    };
NOOLITH_SERVER_KIND(ServerItemDetector, ServerItemTorch)
NOOLITH_SERVER_KIND(ServerItemArtefact, ServerItem)
NOOLITH_SERVER_KIND(ServerItemGrenade, ServerItem)
NOOLITH_SERVER_KIND(ServerItemExplosive, ServerItem)
NOOLITH_SERVER_KIND(ServerItemCustomOutfit, ServerItem)
NOOLITH_SERVER_KIND(ServerItemHelmet, ServerItem)
NOOLITH_SERVER_KIND(ServerItemWeaponMagazined, ServerItemWeapon)
NOOLITH_SERVER_KIND(ServerItemWeaponMagazinedWGL, ServerItemWeaponMagazined)
NOOLITH_SERVER_KIND(ServerItemWeaponShotgun, ServerItemWeapon)
NOOLITH_SERVER_KIND(ServerItemWeaponAutoShotgun, ServerItemWeaponShotgun)
#undef NOOLITH_SERVER_KIND

class ServerItemBolt : public ServerItem
{
public:
    explicit ServerItemBolt(const char* section) : ServerItem(section) { flags &= ~(UseSwitches | SwitchOffline); }
    bool can_save() const override { return false; }
    bool used_ai_locations() const override { return false; }
};
} // namespace noolith::script
