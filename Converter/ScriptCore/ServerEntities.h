#pragma once

// X-Ray's server entities (OpenXRay xrServerEntities: the CSE_* classes), the port so far: every
// object of the game has one, holding what the spawn data says about it and what the A-Life
// simulator keeps while it's offline. Each class reads its own part of the spawn packet
// (STATE_Read, by the packet's version) after its bases', as X-Ray does, so a class is laid out
// here exactly as in xrServer_Objects_ALife*.cpp. The scripts' server classes (se_actor,
// se_smart_terrain, ...) derive from these through luabind (ScriptServerEntities.cpp).
//
// Plain C++ (no Unreal types). Positions and angles are X-Ray's (metres; radians).

#include "LuaInclude.h"
#include "ScriptMath.h"

#include <algorithm>
#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith::script
{
class Engine;
class ScriptIni;
class ServerMonsterAbstract;

// NET_Packet (xrCore/net_utils.h), as the server entities and the scripts read and write it: a
// byte buffer with a read position and a write position. Reading past the end gives zeros and
// sets `overrun` (X-Ray asserts), so a wrong layout is found by the caller, not a crash.
class NetPacket
{
public:
    NetPacket() = default;
    explicit NetPacket(std::vector<uint8_t> bytes) : data(std::move(bytes)) {}

    // ---- reading ----
    void r(void* out, size_t count);
    uint8_t r_u8() { return Read<uint8_t>(); }
    uint16_t r_u16() { return Read<uint16_t>(); }
    uint32_t r_u32() { return Read<uint32_t>(); }
    uint64_t r_u64() { return Read<uint64_t>(); }
    int8_t r_s8() { return Read<int8_t>(); }
    int16_t r_s16() { return Read<int16_t>(); }
    int32_t r_s32() { return Read<int32_t>(); }
    int64_t r_s64() { return Read<int64_t>(); }
    float r_float() { return Read<float>(); }
    bool r_bool() { return r_u8() != 0; }
    std::string r_stringZ();
    void r_vec3(Fvector& out);
    // r_matrix: four vec3 rows (i, j, k, c); the fourth column isn't sent.
    void r_matrix(Fvector& i, Fvector& j, Fvector& k, Fvector& c);
    // A unit vector in 16 bits (pvCompress), and one with its length (sdir: direction + float).
    void r_dir(Fvector& out);
    void r_sdir(Fvector& out);
    float r_angle8() { return r_float_q8(0.0f, kPiMul2); }
    float r_angle16() { return r_float_q16(0.0f, kPiMul2); }
    float r_float_q8(float min, float max);
    float r_float_q16(float min, float max);
    uint16_t r_begin() { r_pos = 0; return r_u16(); } // the message id at the start
    bool r_eof() const { return r_pos >= data.size(); }
    uint32_t r_tell() const { return static_cast<uint32_t>(r_pos); }
    uint32_t r_elapsed() const { return static_cast<uint32_t>(data.size() - std::min(r_pos, data.size())); }
    void r_seek(uint32_t pos) { r_pos = std::min<size_t>(pos, data.size()); }
    void r_advance(uint32_t count) { r_seek(static_cast<uint32_t>(r_pos + count)); }

    // ---- writing (appends) ----
    void w(const void* bytes, size_t count);
    void w_u8(uint8_t v) { w(&v, sizeof v); }
    void w_u16(uint16_t v) { w(&v, sizeof v); }
    void w_u32(uint32_t v) { w(&v, sizeof v); }
    void w_u64(uint64_t v) { w(&v, sizeof v); }
    void w_s8(int8_t v) { w(&v, sizeof v); }
    void w_s16(int16_t v) { w(&v, sizeof v); }
    void w_s32(int32_t v) { w(&v, sizeof v); }
    void w_s64(int64_t v) { w(&v, sizeof v); }
    void w_float(float v) { w(&v, sizeof v); }
    void w_bool(bool v) { w_u8(v ? 1 : 0); }
    void w_stringZ(const char* text);
    void w_vec3(const Fvector& v);
    void w_matrix(const Fvector& i, const Fvector& j, const Fvector& k, const Fvector& c);
    void w_dir(const Fvector& v);
    void w_sdir(const Fvector& v);
    void w_angle8(float a) { w_float_q8(a, 0.0f, kPiMul2); }
    void w_angle16(float a) { w_float_q16(a, 0.0f, kPiMul2); }
    void w_float_q8(float v, float min, float max);
    void w_float_q16(float v, float min, float max);
    void w_begin(uint16_t messageId) { data.clear(); r_pos = 0; w_u16(messageId); }
    uint32_t w_tell() const { return static_cast<uint32_t>(data.size()); }
    // w_chunk_open8/16 write a size placeholder and give its position; w_chunk_close8/16 fill it in.
    uint32_t w_chunk_open8();
    void w_chunk_close8(uint32_t position);
    uint32_t w_chunk_open16();
    void w_chunk_close16(uint32_t position);

    const std::vector<uint8_t>& Data() const { return data; }
    size_t ReadPosition() const { return r_pos; }
    bool Overrun() const { return overrun; }

private:
    static constexpr float kPiMul2 = 6.2831853071795865f;
    template <class T>
    T Read()
    {
        T value{};
        r(&value, sizeof value);
        return value;
    }
    std::vector<uint8_t> data;
    size_t r_pos = 0;
    bool overrun = false;
};

// cse_abstract (CSE_Abstract): what every entity has; Spawn_Read reads the M_SPAWN message.
class ServerAbstract
{
public:
    explicit ServerAbstract(const char* section);
    virtual ~ServerAbstract() = default;

    // CSE_Abstract::Spawn_Read: the spawn header (section, name, position, ids, version ...), then
    // the entity's own state through STATE_Read. False (with the reason) if it isn't a spawn packet.
    // Afterwards stateSize and stateRead say whether the state's layout matched the packet.
    bool Spawn_Read(NetPacket& packet, std::string* error = nullptr);
    virtual void STATE_Read(NetPacket& packet, uint16_t size) { (void)packet; (void)size; }
    virtual void STATE_Write(NetPacket& packet) { (void)packet; }
    virtual void UPDATE_Read(NetPacket& packet) { (void)packet; }
    virtual void UPDATE_Write(NetPacket& packet) { (void)packet; }
    // The C++ class as X-Ray names it, for reports.
    virtual const char* ClassName() const { return "CSE_Abstract"; }

    int clsid() const { return scriptClsid; }

    uint16_t id = 0xFFFF;
    uint16_t parentId = 0xFFFF;  // ID_Parent: the object it's inside (an item in an inventory)
    uint16_t idPhantom = 0xFFFF;
    uint16_t version = 0;        // m_wVersion: the spawn data's version (128 in Call of Pripyat)
    uint16_t scriptVersion = 0;  // m_script_version (12 in Call of Pripyat)
    uint16_t spawnId = 0xFFFF;   // m_tSpawnID: its spawn point (all.spawn vertex)
    uint16_t respawnTime = 0;
    uint16_t spawnFlags = 0;     // s_flags (M_SPAWN_*)
    uint16_t gameType = 0;
    uint8_t gameId = 0;          // s_gameid
    uint8_t rp = 0xFE;           // s_RP
    Fvector position;            // o_Position
    Fvector angle;               // o_Angle
    std::string sectionName;     // s_name
    std::string nameReplace;     // s_name_replace: the object's own name ("actor", "zat_b12")
    std::vector<uint8_t> clientData;
    int scriptClsid = -1;
    uint16_t stateSize = 0, stateRead = 0; // after Spawn_Read: the state's bytes, and how many STATE_Read took
};

// cse_alife_object (CSE_ALifeObject)
class ServerALifeObject : public ServerAbstract
{
public:
    enum Flags : uint32_t
    {
        flUseSwitches = 1u << 0,
        flSwitchOnline = 1u << 1,
        flSwitchOffline = 1u << 2,
        flInteractive = 1u << 3,
        flVisibleForAI = 1u << 4,
        flUsefulForAI = 1u << 5,
        flOfflineNoMove = 1u << 6,
        flUsedAI_Locations = 1u << 7,
        flUseGroupBehaviour = 1u << 8,
        flCanSave = 1u << 9,
        flVisibleForMap = 1u << 10,
        flUseSmartTerrains = 1u << 11,
        flCheckForSeparator = 1u << 12,
        flCorpseRemoval = 1u << 13,
    };

    explicit ServerALifeObject(const char* section);
    ~ServerALifeObject() override;
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeObject"; }

    bool can_switch_online() const { return Has(flSwitchOnline); }
    void can_switch_online(bool value) { Set(flSwitchOnline, value); }
    bool can_switch_offline() const { return Has(flSwitchOffline); }
    void can_switch_offline(bool value) { Set(flSwitchOffline, value); }
    bool interactive() const { return Has(flInteractive); }
    bool used_ai_locations() const { return Has(flUsedAI_Locations); }
    void use_ai_locations(bool value) { Set(flUsedAI_Locations, value); }
    bool visible_for_map() const { return Has(flVisibleForMap); }
    void visible_for_map(bool value) { Set(flVisibleForMap, value); }
    bool can_save() const { return Has(flCanSave); }
    // move_offline: the simulator moves the object along the game graph while it's offline
    // (X-Ray's flOfflineNoMove, the other way round).
    bool move_offline() const { return !Has(flOfflineNoMove); }
    void move_offline(bool value) { Set(flOfflineNoMove, !value); }
    // spawn_ini(): the spawn's custom data (m_ini_string, "[smart_terrain]\ncfg = ...") as an ini
    // file, made on first use and kept with the object.
    ScriptIni* SpawnIni();

    bool online = false;
    uint32_t levelVertexId = 0xFFFFFFFFu; // m_tNodeID
    uint16_t gameVertexId = 0xFFFF;       // m_tGraphID
    float distance = 0.0f;                // m_fDistance
    uint32_t directControl = 1;           // m_bDirectControl
    uint32_t flags;                       // m_flags
    std::string iniString;                // m_ini_string: the custom data
    uint32_t storyId = 0xFFFFFFFFu;       // m_story_id
    uint32_t spawnStoryId = 0xFFFFFFFFu;  // m_spawn_story_id

private:
    bool Has(uint32_t flag) const { return (flags & flag) != 0; }
    void Set(uint32_t flag, bool value) { flags = value ? (flags | flag) : (flags & ~flag); }
    std::unique_ptr<ScriptIni> spawnIni;
};

// cse_alife_dynamic_object (CSE_ALifeDynamicObject): what the simulator calls the scripts' server classes on.
class ServerDynamicObject : public ServerALifeObject
{
public:
    explicit ServerDynamicObject(const char* section) : ServerALifeObject(section) {}
    const char* ClassName() const override { return "CSE_ALifeDynamicObject"; }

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
    void visual_read(NetPacket& packet, uint16_t version);
    std::string visualName; // "actors\\hero\\stalker_hero_1"
    uint8_t visualFlags = 0;
};

// cse_alife_dynamic_object_visual (CSE_ALifeDynamicObjectVisual)
class ServerDynamicObjectVisual : public ServerDynamicObject, public ServerVisual
{
public:
    explicit ServerDynamicObjectVisual(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeDynamicObjectVisual"; }
};

// cse_ph_skeleton (CSE_PHSkeleton): a skeleton's startup animation and its saved physics.
class ServerPhSkeleton
{
public:
    enum : uint8_t { flActive = 1 << 0, flSpawnCopy = 1 << 1, flSavedData = 1 << 2, flNotSave = 1 << 3 };
    virtual ~ServerPhSkeleton() = default;
    // False when the packet holds saved bone data, which isn't read yet (the read stops there).
    bool skeleton_read(NetPacket& packet);
    std::string startupAnimation; // "$editor", "idle"
    uint8_t skeletonFlags = 0;
    uint16_t sourceId = 0xFFFF;
};

// cse_shape (CSE_Shape): the spheres and boxes of a zone or restrictor (its cform).
class ServerShape
{
public:
    struct Shape
    {
        uint8_t type = 0; // 0 sphere, 1 box
        Fvector center;   // the sphere's
        float radius = 0.0f;
        Fvector box[4];   // the box's i, j, k and c rows (an oriented box's half axes and centre)
    };
    virtual ~ServerShape() = default;
    void cform_read(NetPacket& packet);
    std::vector<Shape> shapes;
};

// cse_alife_schedulable (CSE_ALifeSchedulable): the simulator calls update() on these.
class ServerSchedulable
{
public:
    virtual ~ServerSchedulable() = default;
};

// cse_alife_space_restrictor (CSE_ALifeSpaceRestrictor)
class ServerSpaceRestrictor : public ServerDynamicObject, public ServerShape
{
public:
    enum RestrictorType : uint8_t { eRestrictorTypeNone = 0, eRestrictorTypeOut = 1, eRestrictorTypeIn = 2, eDefaultRestrictorTypeNone = 3 };
    explicit ServerSpaceRestrictor(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeSpaceRestrictor"; }
    uint8_t restrictorType = eDefaultRestrictorTypeNone; // m_space_restrictor_type
};

// cse_alife_smart_zone (CSE_ALifeSmartZone): a smart terrain; the scripts' se_smart_terrain does the work.
class ServerSmartZone : public ServerSpaceRestrictor, public ServerSchedulable
{
public:
    explicit ServerSmartZone(const char* section) : ServerSpaceRestrictor(section) {}
    const char* ClassName() const override { return "CSE_ALifeSmartZone"; }
    virtual void update() {}
    virtual void register_npc(ServerMonsterAbstract*) {}
    virtual void unregister_npc(ServerMonsterAbstract*) {}
    virtual bool enabled(const ServerMonsterAbstract*) const { return true; }
    virtual bool suitable(const ServerMonsterAbstract*) const { return false; }
    virtual float detect_probability() const { return 0.0f; }
    virtual void smart_touch(ServerMonsterAbstract*) {}
};

// cse_alife_level_changer (CSE_ALifeLevelChanger)
class ServerLevelChanger : public ServerSpaceRestrictor
{
public:
    explicit ServerLevelChanger(const char* section) : ServerSpaceRestrictor(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeLevelChanger"; }
    uint16_t destGameVertexId = 0xFFFF; // m_tNextGraphID
    uint32_t destLevelVertexId = 0xFFFFFFFFu; // m_tNextNodeID
    Fvector destPosition;        // m_tNextPosition
    Fvector destAngles;          // m_tAngles
    std::string destLevelName;   // m_caLevelToChange
    std::string destLevelPoint;  // m_caLevelPointToChange
    bool silentMode = false;     // m_SilentMode
};

// cse_smart_cover (CSE_SmartCover)
class ServerSmartCover : public ServerDynamicObject, public ServerShape
{
public:
    explicit ServerSmartCover(const char* section) : ServerDynamicObject(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_SmartCover"; }
    const char* description() const { return descriptionName.c_str(); }
    std::string descriptionName;           // m_description ("animpoint_stay_wall")
    float holdPositionTime = 0.0f;         // m_hold_position_time
    float enterMinEnemyDistance = 15.0f;   // m_enter_min_enemy_distance
    float exitMinEnemyDistance = 10.0f;    // m_exit_min_enemy_distance
    bool isCombatCover = true;             // m_is_combat_cover
    bool canFire = true;                   // m_can_fire
    luabind::object availableLoopholes;    // set_available_loopholes: the scripts' table (kept, unused)
};

// cse_custom_zone (CSE_ALifeCustomZone): an anomaly's power and timing.
class ServerCustomZone : public ServerSpaceRestrictor
{
public:
    explicit ServerCustomZone(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeCustomZone"; }
    float maxPower = 0.0f;            // m_maxPower
    uint32_t ownerId = 0xFFFFFFFFu;   // m_owner_id
    uint32_t enabledTime = 0;         // m_enabled_time
    uint32_t disabledTime = 0;        // m_disabled_time
    uint32_t startTimeShift = 0;      // m_start_time_shift
};

// cse_anomalous_zone (CSE_ALifeAnomalousZone)
class ServerAnomalousZone : public ServerCustomZone
{
public:
    explicit ServerAnomalousZone(const char* section) : ServerCustomZone(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeAnomalousZone"; }
    float offlineInteractiveRadius = 30.0f; // m_offline_interactive_radius
    uint16_t artefactSpawnCount = 32;       // m_artefact_spawn_count
    uint32_t artefactPositionOffset = 0;    // m_artefact_position_offset
};

// cse_motion (CSE_Motion): the name of a motion (a torrid zone's flame, a helicopter's).
class ServerMotion
{
public:
    virtual ~ServerMotion() = default;
    void motion_read(NetPacket& packet) ;
    std::string motionName;
};

// cse_torrid_zone (CSE_ALifeTorridZone)
class ServerTorridZone : public ServerCustomZone, public ServerMotion
{
public:
    explicit ServerTorridZone(const char* section) : ServerCustomZone(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeTorridZone"; }
};

// cse_zone_visual (CSE_ALifeZoneVisual): an anomaly with a model (burning fuzz, amoeba).
class ServerZoneVisual : public ServerAnomalousZone, public ServerVisual
{
public:
    explicit ServerZoneVisual(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeZoneVisual"; }
    std::string startupAnimation; // "idle"
    std::string attackAnimation;  // "attack"
};

// cse_alife_team_base_zone (CSE_ALifeTeamBaseZone)
class ServerTeamBaseZone : public ServerSpaceRestrictor
{
public:
    explicit ServerTeamBaseZone(const char* section) : ServerSpaceRestrictor(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeTeamBaseZone"; }
    uint32_t team = 0;
};

// cse_alife_object_physic (CSE_ALifeObjectPhysic): loose objects, doors.
class ServerObjectPhysic : public ServerDynamicObjectVisual, public ServerPhSkeleton
{
public:
    enum Type : uint32_t { epotBox = 0, epotFixedChain = 1, epotFreeChain = 2, epotSkeleton = 3 };
    explicit ServerObjectPhysic(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeObjectPhysic"; }
    uint32_t type = epotSkeleton;
    float mass = 10.0f;
    std::string fixedBones;
};

// cse_alife_object_hanging_lamp (CSE_ALifeObjectHangingLamp)
class ServerObjectHangingLamp : public ServerDynamicObjectVisual, public ServerPhSkeleton
{
public:
    enum : uint16_t { flPhysic = 1 << 0, flCastShadow = 1 << 1, flR1 = 1 << 2, flR2 = 1 << 3, flTypeSpot = 1 << 4, flPointAmbient = 1 << 5 };
    explicit ServerObjectHangingLamp(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeObjectHangingLamp"; }
    uint32_t color = 0xFFFFFFFFu;
    float brightness = 1.0f;
    std::string colorAnimator;
    float range = 10.0f;
    uint16_t lampFlags = flPhysic | flCastShadow | flR1 | flR2;
    std::string fixedBones;
    float health = 1.0f;
    float virtualSize = 0.0f, ambientRadius = 0.0f, ambientPower = 0.0f;
    std::string ambientTexture, lightTexture, lightMainBone, lightAmbientBone, glowTexture;
    float spotConeAngle = 0.0f, glowRadius = 0.0f;
    float volumetricQuality = 1.0f, volumetricIntensity = 1.0f, volumetricDistance = 1.0f;
};

// cse_alife_object_breakable (CSE_ALifeObjectBreakable)
class ServerObjectBreakable : public ServerDynamicObjectVisual
{
public:
    explicit ServerObjectBreakable(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeObjectBreakable"; }
    float health = 1.0f;
};

// cse_alife_object_climable (CSE_ALifeObjectClimable): a ladder.
class ServerObjectClimable : public ServerDynamicObject, public ServerShape
{
public:
    explicit ServerObjectClimable(const char* section) : ServerDynamicObject(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeObjectClimable"; }
    std::string material;
};

// cse_alife_object_projector (CSE_ALifeObjectProjector): a searchlight.
class ServerObjectProjector : public ServerDynamicObjectVisual
{
public:
    explicit ServerObjectProjector(const char* section) : ServerDynamicObjectVisual(section) {}
    const char* ClassName() const override { return "CSE_ALifeObjectProjector"; }
};

// cse_alife_inventory_box (CSE_ALifeInventoryBox): a container.
class ServerInventoryBox : public ServerDynamicObjectVisual
{
public:
    explicit ServerInventoryBox(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeInventoryBox"; }
    bool canTake = true;
    bool closed = false;
    std::string tipText = "inventory_box_use";
};

// cse_alife_car (CSE_ALifeCar): the vehicles of Shadow of Chernobyl and Clear Sky.
class ServerCar : public ServerDynamicObjectVisual, public ServerPhSkeleton
{
public:
    explicit ServerCar(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeCar"; }
    float health = 1.0f;
};

// cse_alife_creature_crow (CSE_ALifeCreatureCrow)
class ServerCreatureCrow;

// cse_alife_helicopter (CSE_ALifeHelicopter)
class ServerHelicopter : public ServerDynamicObjectVisual, public ServerMotion, public ServerPhSkeleton
{
public:
    explicit ServerHelicopter(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeHelicopter"; }
    std::string heliStartupAnimation; // the helicopter's own startup_animation, besides its skeleton's
    std::string engineSound;
};

// cse_alife_inventory_item (CSE_ALifeInventoryItem): an item's condition and upgrades.
class ServerInventoryItem
{
public:
    virtual ~ServerInventoryItem() = default;
    void item_read(NetPacket& packet, uint16_t version);
    float condition = 1.0f;                 // m_fCondition
    std::vector<std::string> upgrades;      // m_upgrades
};

// cse_alife_item (CSE_ALifeItem)
class ServerItem : public ServerDynamicObjectVisual, public ServerInventoryItem
{
public:
    explicit ServerItem(const char* section) : ServerDynamicObjectVisual(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItem"; }
    bool bfUseful() const { return true; }
};

// cse_alife_item_ammo (CSE_ALifeItemAmmo)
class ServerItemAmmo : public ServerItem
{
public:
    explicit ServerItemAmmo(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemAmmo"; }
    uint16_t elapsed = 0;     // a_elapsed: rounds left in the box
    uint16_t boxSize = 0;     // the section's box_size
};

// cse_alife_item_weapon (CSE_ALifeItemWeapon)
class ServerItemWeapon : public ServerItem
{
public:
    explicit ServerItemWeapon(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemWeapon"; }
    uint16_t ammoCurrent = 0, ammoElapsed = 0;
    uint8_t weaponState = 0;  // wpn_state
    uint8_t addonFlags = 0;   // m_addon_flags
    uint8_t ammoType = 0;
    bool zoom = false;        // m_bZoom
    uint16_t ammoMagazineSize = 0; // the section's ammo_mag_size
};

class ServerItemWeaponMagazined : public ServerItemWeapon
{
public:
    explicit ServerItemWeaponMagazined(const char* section) : ServerItemWeapon(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemWeaponMagazined"; }
};

class ServerItemWeaponMagazinedWGl : public ServerItemWeaponMagazined
{
public:
    explicit ServerItemWeaponMagazinedWGl(const char* section) : ServerItemWeaponMagazined(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemWeaponMagazinedWGL"; }
    bool grenadeMode = false; // m_bGrenadeMode
};

class ServerItemWeaponShotgun : public ServerItemWeapon
{
public:
    explicit ServerItemWeaponShotgun(const char* section) : ServerItemWeapon(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemWeaponShotGun"; }
};

class ServerItemWeaponAutoShotgun : public ServerItemWeapon
{
public:
    explicit ServerItemWeaponAutoShotgun(const char* section) : ServerItemWeapon(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemWeaponAutoShotGun"; }
};

class ServerItemGrenade : public ServerItem
{
public:
    explicit ServerItemGrenade(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemGrenade"; }
};

class ServerItemExplosive : public ServerItem
{
public:
    explicit ServerItemExplosive(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemExplosive"; }
};

class ServerItemBolt : public ServerItem
{
public:
    explicit ServerItemBolt(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemBolt"; }
};

class ServerItemTorch : public ServerItem
{
public:
    explicit ServerItemTorch(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemTorch"; }
};

class ServerItemDetector : public ServerItem
{
public:
    explicit ServerItemDetector(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemDetector"; }
};

class ServerItemPda : public ServerItem
{
public:
    explicit ServerItemPda(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemPDA"; }
    uint16_t originalOwner = 0xFFFF;   // m_original_owner
    std::string specificCharacter;     // m_specific_character
    std::string infoPortion;           // m_info_portion
};

class ServerItemDocument : public ServerItem
{
public:
    explicit ServerItemDocument(const char* section) : ServerItem(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeItemDocument"; }
    std::string document; // m_wDoc
};

class ServerItemArtefact : public ServerItem
{
public:
    explicit ServerItemArtefact(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemArtefact"; }
};

class ServerItemCustomOutfit : public ServerItem
{
public:
    explicit ServerItemCustomOutfit(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemCustomOutfit"; }
};

class ServerItemHelmet : public ServerItem
{
public:
    explicit ServerItemHelmet(const char* section) : ServerItem(section) {}
    const char* ClassName() const override { return "CSE_ALifeItemHelmet"; }
};

// cse_alife_creature_abstract (CSE_ALifeCreatureAbstract): a living thing's team, squad and group
// (s_team, s_squad, s_group), its health (fHealth, 0..1; alive while above 0) and who killed it.
class ServerCreatureAbstract : public ServerDynamicObjectVisual
{
public:
    explicit ServerCreatureAbstract(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeCreatureAbstract"; }

    uint8_t g_team() const { return team; }
    uint8_t g_squad() const { return squad; }
    uint8_t g_group() const { return group; }
    bool alive() const { return health > 0.0f; }
    float get_health() const { return health; }
    // on_death(killer): the scripts' server classes override it (se_stalker's tells its smart terrain).
    virtual void on_death(ServerAbstract* killer) { (void)killer; }

    uint8_t team = 0, squad = 0, group = 0;
    float health = 1.0f;
    std::vector<uint16_t> dynamicOutRestrictions, dynamicInRestrictions;
    uint16_t killerId = 0xFFFF;
    uint64_t gameDeathTime = 0;
};

// cse_alife_creature_crow (CSE_ALifeCreatureCrow): a crow, a creature with nothing more.
class ServerCreatureCrow : public ServerCreatureAbstract
{
public:
    explicit ServerCreatureCrow(const char* section) : ServerCreatureAbstract(section) {}
    const char* ClassName() const override { return "CSE_ALifeCreatureCrow"; }
};

// CALifeMonsterBrain: a monster's offline brain; the scripts only switch its task choice off.
class ServerMonsterBrain
{
public:
    void can_choose_alife_tasks(bool value) { canChooseTasks = value; }
    void update() {}
    bool canChooseTasks = true;
};

// cse_alife_monster_abstract (CSE_ALifeMonsterAbstract): a creature the simulator moves along the
// game graph and puts in squads (its group, m_group_id) and smart terrains.
class ServerMonsterAbstract : public ServerCreatureAbstract, public ServerSchedulable
{
public:
    explicit ServerMonsterAbstract(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeMonsterAbstract"; }

    ServerMonsterBrain* brain() { return &monsterBrain; }
    uint16_t smart_terrain_id() const { return smartTerrainId; }
    void clear_smart_terrain() { smartTerrainId = 0xFFFF; }
    int rank() const { return monsterRank; }
    void kill() { health = 0.0f; }
    virtual void update() {}

    uint16_t nextGameVertexId = 0xFFFF;  // m_tNextGraphID (from the update packet)
    uint16_t prevGameVertexId = 0xFFFF;  // m_tPrevGraphID
    float distanceFromPoint = 0.0f;      // m_fDistanceFromPoint
    float distanceToPoint = 0.0f;        // m_fDistanceToPoint
    std::string outSpaceRestrictors;     // m_out_space_restrictors: restrictor names, comma-separated
    std::string inSpaceRestrictors;      // m_in_space_restrictors
    uint16_t smartTerrainId = 0xFFFF;    // m_smart_terrain_id
    bool taskReached = false;            // m_task_reached
    uint16_t groupId = 0xFFFF;           // m_group_id: the squad (cse_alife_online_offline_group) it's in
    float goingSpeed = 0.0f;             // m_fGoingSpeed (the section's going_speed)
    float currentSpeed = 0.0f;           // m_fCurrentLevelGoingSpeed
    int monsterRank = 0;                 // m_rank (the section's rank)
    ServerMonsterBrain monsterBrain;
};

// cse_alife_trader_abstract (CSE_ALifeTraderAbstract): a character's profile (its
// specific_character), community, rank, reputation and money.
class ServerTraderAbstract
{
public:
    virtual ~ServerTraderAbstract() = default;
    void trader_read(NetPacket& packet, uint16_t version);

    uint32_t money = 0;                       // m_dwMoney
    std::string specificCharacter;            // m_SpecificCharacter
    uint32_t traderFlags = 0;                 // m_trader_flags
    std::string characterProfile = "default"; // m_sCharacterProfile: the section's character_profile when it has one
    int communityIndex = -1;                  // m_community_index
    std::string community = "stalker";
    int rank = 0;                             // m_rank
    int reputation = 0;                       // m_reputation
    std::string characterName;                // m_character_name
    bool deadBodyCanTake = true, deadBodyClosed = false;
};

// cse_alife_human_abstract (CSE_ALifeHumanAbstract)
class ServerHumanAbstract : public ServerTraderAbstract, public ServerMonsterAbstract
{
public:
    explicit ServerHumanAbstract(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeHumanAbstract"; }
    void set_rank(int value) { ServerTraderAbstract::rank = value; }
    std::vector<uint8_t> equipmentPreferences, mainWeaponPreferences; // m_tpaEquipmentPreferences, m_tpaMainWeaponPreferences
};

// cse_alife_human_stalker (CSE_ALifeHumanStalker)
class ServerHumanStalker : public ServerHumanAbstract, public ServerPhSkeleton
{
public:
    explicit ServerHumanStalker(const char* section) : ServerHumanAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeHumanStalker"; }
    std::string startDialog; // m_start_dialog
};

// cse_alife_monster_base (CSE_ALifeMonsterBase)
class ServerMonsterBase : public ServerMonsterAbstract, public ServerPhSkeleton
{
public:
    explicit ServerMonsterBase(const char* section) : ServerMonsterAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeMonsterBase"; }
    uint16_t specObjectId = 0xFFFF; // m_spec_object_id
};

// cse_alife_psydog_phantom (CSE_ALifePsyDogPhantom)
class ServerPsyDogPhantom : public ServerMonsterBase
{
public:
    explicit ServerPsyDogPhantom(const char* section) : ServerMonsterBase(section) {}
    const char* ClassName() const override { return "CSE_ALifePsyDogPhantom"; }
};

// cse_alife_monster_zombie (CSE_ALifeMonsterZombie)
class ServerMonsterZombie : public ServerMonsterAbstract
{
public:
    explicit ServerMonsterZombie(const char* section) : ServerMonsterAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeMonsterZombie"; }
    float eyeFov = 0.0f, eyeRange = 0.0f, minRange = 0.0f, maxRange = 0.0f, attackSpeed = 0.0f, maxPursuitRadius = 0.0f, maxHomeRadius = 0.0f, hitPower = 0.0f;
    uint16_t hitInterval = 0;
    float attackDistance = 0.0f, attackAngle = 0.0f;
};

// cse_alife_monster_rat (CSE_ALifeMonsterRat)
class ServerMonsterRat : public ServerMonsterAbstract, public ServerInventoryItem
{
public:
    explicit ServerMonsterRat(const char* section) : ServerMonsterAbstract(section) {}
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeMonsterRat"; }
};

// cse_alife_trader (CSE_ALifeTrader): the fixed traders of Shadow of Chernobyl.
class ServerTrader : public ServerDynamicObjectVisual, public ServerTraderAbstract
{
public:
    explicit ServerTrader(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeTrader"; }
};

// cse_alife_creature_actor (CSE_ALifeCreatureActor): the player's server object, se_actor's base.
class ServerCreatureActor : public ServerCreatureAbstract, public ServerTraderAbstract, public ServerPhSkeleton
{
public:
    explicit ServerCreatureActor(const char* section);
    void STATE_Read(NetPacket& packet, uint16_t size) override;
    const char* ClassName() const override { return "CSE_ALifeCreatureActor"; }
    uint16_t holderId = 0xFFFF; // m_holderID: the vehicle it's in
};

// cse_alife_online_offline_group (CSE_ALifeOnlineOfflineGroup): a squad of monsters or stalkers,
// moved as one while offline; the scripts' sim_squad_scripted derives from it.
class ServerOnlineOfflineGroup : public ServerDynamicObject, public ServerSchedulable
{
public:
    explicit ServerOnlineOfflineGroup(const char* section) : ServerDynamicObject(section) {}
    const char* ClassName() const override { return "CSE_ALifeOnlineOfflineGroup"; }

    // register_member(id): the object (a cse_alife_monster_abstract in the simulator) joins; the
    // first in becomes the commander. False if it's unknown or not a monster.
    bool register_member(uint16_t id);
    void unregister_member(uint16_t id);
    uint16_t commander_id() const;
    uint32_t npc_count() const { return static_cast<uint32_t>(members.size()); }
    void clear_location_types() { locationTypes.clear(); }
    void add_location_type(const char* mask) { if (mask) locationTypes.push_back(mask); }
    void force_change_position(const Fvector& newPosition) { position = newPosition; }
    virtual void update() {}

    std::map<uint16_t, ServerMonsterAbstract*> members; // m_members, by id
    std::vector<std::string> locationTypes;              // the terrain masks the squad may use
};

// CALifeSmartTerrainTask: where a smart terrain (or the actor) is, as a destination.
class SmartTerrainTask
{
public:
    SmartTerrainTask(uint16_t gameVertex, uint32_t levelVertex) : gameVertexId(gameVertex), levelVertexId(levelVertex) {}
    // A point of a patrol path (its first, or the one at the index); X-Ray stops on an unknown path, so does this.
    explicit SmartTerrainTask(const char* patrolPath, uint32_t pointIndex = 0);
    uint16_t game_vertex_id() const { return gameVertexId; }
    uint32_t level_vertex_id() const { return levelVertexId; }
    Fvector position() const;
    uint16_t gameVertexId;
    uint32_t levelVertexId;
};

// CObjectFactory's server classes (object_factory_register.cpp): the entity for an engine class
// (a clsid such as "O_BRKBL"); nullptr for an unknown one or one the port leaves to the scripts.
std::unique_ptr<ServerDynamicObject> MakeEngineServerObject(const std::string& clsidText, const char* section);
} // namespace noolith::script
