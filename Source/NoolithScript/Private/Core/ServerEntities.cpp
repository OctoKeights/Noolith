// The server entities' spawn data (OpenXRay xrServerEntities: xrServer_Object_Base.cpp's
// Spawn_Read, then each class's STATE_Read in xrServer_Objects_ALife.cpp, _Monsters.cpp and
// _Items.cpp), read by the spawn data's version as X-Ray reads it, so every released game's
// all.spawn decodes. The layouts were checked against Call of Pripyat's all.spawn (version 128);
// ALifeSimulator::SpawnNewObjects reports any object whose state doesn't read to its end.

#include "Compiler.h"

#include "ServerEntities.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/AllSpawn.h"
#include "NoolithData/Ini.h"
#include "ScriptCore.h"
#include "ScriptIni.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace noolith::script
{
// ---------------------------------------------------------------------------------------------
// NetPacket

void NetPacket::r(void* out, size_t count)
{
    if (r_pos + count > data.size())
    {
        overrun = true;
        std::memset(out, 0, count);
        r_pos = data.size();
        return;
    }
    std::memcpy(out, data.data() + r_pos, count);
    r_pos += count;
}

std::string NetPacket::r_stringZ()
{
    const size_t start = std::min(r_pos, data.size());
    size_t end = start;
    while (end < data.size() && data[end] != 0)
        ++end;
    std::string text(reinterpret_cast<const char*>(data.data() + start), end - start);
    if (end >= data.size())
        overrun = true;
    r_pos = std::min(end + 1, data.size());
    return text;
}

void NetPacket::r_vec3(Fvector& out)
{
    out.x = r_float();
    out.y = r_float();
    out.z = r_float();
}

void NetPacket::r_matrix(Fvector& i, Fvector& j, Fvector& k, Fvector& c)
{
    r_vec3(i);
    r_vec3(j);
    r_vec3(k);
    r_vec3(c);
}

void NetPacket::r_dir(Fvector& out)
{
    float v[3];
    ai::DecompressNormal(r_u16(), v);
    out.set(v[0], v[1], v[2]);
}

void NetPacket::r_sdir(Fvector& out)
{
    r_dir(out);
    const float magnitude = r_float();
    out.mul(magnitude);
}

float NetPacket::r_float_q8(float min, float max)
{
    const uint8_t q = r_u8();
    return min + (max - min) * (static_cast<float>(q) / 255.0f);
}

float NetPacket::r_float_q16(float min, float max)
{
    const uint16_t q = r_u16();
    return min + (max - min) * (static_cast<float>(q) / 65535.0f);
}

void NetPacket::w(const void* bytes, size_t count)
{
    const auto* p = static_cast<const uint8_t*>(bytes);
    data.insert(data.end(), p, p + count);
}

void NetPacket::w_stringZ(const char* text)
{
    const char* s = text ? text : "";
    w(s, std::strlen(s) + 1);
}

void NetPacket::w_vec3(const Fvector& v)
{
    w_float(v.x);
    w_float(v.y);
    w_float(v.z);
}

void NetPacket::w_matrix(const Fvector& i, const Fvector& j, const Fvector& k, const Fvector& c)
{
    w_vec3(i);
    w_vec3(j);
    w_vec3(k);
    w_vec3(c);
}

void NetPacket::w_dir(const Fvector&)
{
    w_u16(0); // pvCompress isn't ported: nothing written reads a direction back yet
}

void NetPacket::w_sdir(const Fvector& v)
{
    w_dir(v);
    w_float(v.magnitude());
}

void NetPacket::w_float_q8(float v, float min, float max)
{
    const float t = max > min ? std::clamp((v - min) / (max - min), 0.0f, 1.0f) : 0.0f;
    w_u8(static_cast<uint8_t>(t * 255.0f + 0.5f));
}

void NetPacket::w_float_q16(float v, float min, float max)
{
    const float t = max > min ? std::clamp((v - min) / (max - min), 0.0f, 1.0f) : 0.0f;
    w_u16(static_cast<uint16_t>(t * 65535.0f + 0.5f));
}

uint32_t NetPacket::w_chunk_open8()
{
    const uint32_t position = w_tell();
    w_u8(0);
    return position;
}

void NetPacket::w_chunk_close8(uint32_t position)
{
    if (position < data.size())
        data[position] = static_cast<uint8_t>(std::min<uint32_t>(w_tell() - position - 1, 255));
}

uint32_t NetPacket::w_chunk_open16()
{
    const uint32_t position = w_tell();
    w_u16(0);
    return position;
}

void NetPacket::w_chunk_close16(uint32_t position)
{
    if (position + 1 < data.size())
    {
        const uint16_t size = static_cast<uint16_t>(std::min<uint32_t>(w_tell() - position - 2, 0xFFFF));
        std::memcpy(data.data() + position, &size, sizeof size);
    }
}

// ---------------------------------------------------------------------------------------------
// Section defaults (the constructors read pSettings)

namespace
{
const std::string* SectionValue(const char* section, const char* key)
{
    Engine* engine = Engine::Current();
    Ini* ini = engine ? engine->SystemIni() : nullptr;
    return ini && section ? ini->ReadString(section, key) : nullptr;
}

std::string SectionString(const char* section, const char* key, const char* fallback)
{
    const std::string* value = SectionValue(section, key);
    return value ? *value : fallback;
}

float SectionFloat(const char* section, const char* key, float fallback)
{
    const std::string* value = SectionValue(section, key);
    return value ? static_cast<float>(std::atof(value->c_str())) : fallback;
}

int SectionInt(const char* section, const char* key, int fallback)
{
    const std::string* value = SectionValue(section, key);
    return value ? std::atoi(value->c_str()) : fallback;
}
} // namespace

// ---------------------------------------------------------------------------------------------
// cse_abstract

ServerAbstract::ServerAbstract(const char* section) : sectionName(section ? section : "") {}

bool ServerAbstract::Spawn_Read(NetPacket& packet, std::string* error)
{
    // CSE_Abstract::Spawn_Read
    constexpr uint16_t M_SPAWN = 1;
    constexpr uint16_t M_SPAWN_VERSION = 1 << 5;
    if (packet.r_begin() != M_SPAWN)
    {
        if (error)
            *error = "not a spawn packet";
        return false;
    }
    sectionName = packet.r_stringZ();
    nameReplace = packet.r_stringZ();
    gameId = packet.r_u8();
    rp = packet.r_u8();
    packet.r_vec3(position);
    packet.r_vec3(angle);
    respawnTime = packet.r_u16();
    id = packet.r_u16();
    parentId = packet.r_u16();
    idPhantom = packet.r_u16();
    spawnFlags = packet.r_u16();
    if (!(spawnFlags & M_SPAWN_VERSION))
    {
        version = 0;
        if (error)
            *error = "a spawn packet without a version";
        return false;
    }
    version = packet.r_u16();
    if (version > 120)
        gameType = packet.r_u16();
    if (version > 69)
        scriptVersion = packet.r_u16();
    if (version > 70)
    {
        const uint16_t clientDataSize = version > 93 ? packet.r_u16() : packet.r_u8();
        clientData.resize(clientDataSize);
        if (clientDataSize)
            packet.r(clientData.data(), clientDataSize);
    }
    if (version > 79)
        spawnId = packet.r_u16();
    if (version < 112)
    {
        if (version > 82)
            packet.r_float(); // m_spawn_probability
        if (version > 83)
        {
            packet.r_u32();     // m_spawn_flags
            packet.r_stringZ(); // m_spawn_control
            packet.r_u32();     // m_max_spawn_count
            packet.r_u32();     // m_spawn_count
            packet.r_u64();     // m_last_spawn_time
        }
        if (version > 84)
        {
            packet.r_u64(); // m_min_spawn_interval
            packet.r_u64(); // m_max_spawn_interval
        }
    }
    const uint16_t size = packet.r_u16(); // the state's size, its own two bytes included
    if (packet.Overrun())
    {
        if (error)
            *error = "a spawn packet shorter than its header";
        return false;
    }
    stateSize = size >= 2 ? static_cast<uint16_t>(size - 2) : 0;
    const size_t stateStart = packet.ReadPosition();
    STATE_Read(packet, size);
    stateRead = static_cast<uint16_t>(std::min<size_t>(packet.ReadPosition() - stateStart, 0xFFFF));
    return true;
}

// ---------------------------------------------------------------------------------------------
// cse_alife_object

ServerALifeObject::ServerALifeObject(const char* section) : ServerAbstract(section), flags(~uint32_t(flOfflineNoMove)) {}

ServerALifeObject::~ServerALifeObject() = default;

void ServerALifeObject::STATE_Read(NetPacket& packet, uint16_t)
{
    // CSE_ALifeObject::STATE_Read
    if (version >= 1)
    {
        if (version > 24)
        {
            if (version < 83)
                packet.r_float(); // m_spawn_probability
        }
        else
            packet.r_u8();
        if (version < 83)
            packet.r_u32(); // m_dwSpawnGroup
        if (version < 4)
            packet.r_u16();
        gameVertexId = packet.r_u16();
        distance = packet.r_float();
    }
    if (version >= 4)
        directControl = packet.r_u32();
    if (version >= 8)
        levelVertexId = packet.r_u32();
    if (version > 22 && version <= 79)
        packet.r_u16(); // m_tSpawnID
    if (version > 23 && version < 84)
        packet.r_stringZ(); // m_spawn_control
    if (version > 49)
        flags = packet.r_u32();
    if (version > 57)
        iniString = packet.r_stringZ();
    if (version > 61)
        storyId = packet.r_u32();
    if (version > 111)
        spawnStoryId = packet.r_u32();
}

ScriptIni* ServerALifeObject::SpawnIni()
{
    if (!spawnIni)
    {
        Engine* engine = Engine::Current();
        spawnIni = std::make_unique<ScriptIni>(engine ? engine->ParseConfig(iniString) : std::make_unique<Ini>());
    }
    return spawnIni.get();
}

// ---------------------------------------------------------------------------------------------
// The visual, the skeleton, the shapes, a motion

void ServerVisual::visual_read(NetPacket& packet, uint16_t version)
{
    visualName = packet.r_stringZ();
    if (version > 103)
        visualFlags = packet.r_u8();
}

ServerDynamicObjectVisual::ServerDynamicObjectVisual(const char* section) : ServerDynamicObject(section)
{
    visualName = SectionString(section, "visual", "");
}

void ServerDynamicObjectVisual::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObject::STATE_Read(packet, size);
    if (version > 31)
        visual_read(packet, version);
}

bool ServerPhSkeleton::skeleton_read(NetPacket& packet)
{
    startupAnimation = packet.r_stringZ();
    skeletonFlags = packet.r_u8();
    sourceId = packet.r_u16();
    return (skeletonFlags & flSavedData) == 0; // the saved bones (data_load) aren't read yet
}

void ServerShape::cform_read(NetPacket& packet)
{
    // CSE_Shape::cform_read: a sphere is its centre and radius, a box an r_matrix (four vec3 rows).
    const uint8_t count = packet.r_u8();
    shapes.clear();
    shapes.reserve(count);
    for (uint8_t i = 0; i < count && !packet.Overrun(); ++i)
    {
        Shape shape;
        shape.type = packet.r_u8();
        if (shape.type == 0)
        {
            packet.r_vec3(shape.center);
            shape.radius = packet.r_float();
        }
        else if (shape.type == 1)
            packet.r_matrix(shape.box[0], shape.box[1], shape.box[2], shape.box[3]);
        shapes.push_back(shape);
    }
}

void ServerMotion::motion_read(NetPacket& packet) { motionName = packet.r_stringZ(); }

// ---------------------------------------------------------------------------------------------
// Restrictors, zones, changers, covers

ServerSpaceRestrictor::ServerSpaceRestrictor(const char* section) : ServerDynamicObject(section)
{
    // Restrictors aren't switched online by the simulator; their shape's what matters.
    flags &= ~uint32_t(flUseSwitches);
}

void ServerSpaceRestrictor::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObject::STATE_Read(packet, size);
    cform_read(packet);
    if (version > 74)
        restrictorType = packet.r_u8();
}

void ServerLevelChanger::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerSpaceRestrictor::STATE_Read(packet, size);
    if (version < 34)
    {
        packet.r_s32(); // m_tLevelID
        packet.r_s32(); // m_tNextLevelID
        return;
    }
    destGameVertexId = packet.r_u16();
    destLevelVertexId = packet.r_u32();
    packet.r_vec3(destPosition);
    packet.r_vec3(destAngles);
    destLevelName = packet.r_stringZ();
    destLevelPoint = packet.r_stringZ();
    if (version > 116)
        silentMode = packet.r_u8() != 0;
}

void ServerSmartCover::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObject::STATE_Read(packet, size);
    cform_read(packet);
    descriptionName = packet.r_stringZ();
    if (version > 119)
        holdPositionTime = packet.r_float();
    if (version > 122)
    {
        enterMinEnemyDistance = packet.r_float();
        exitMinEnemyDistance = packet.r_float();
    }
    if (version > 123)
        isCombatCover = packet.r_u8() != 0;
    if (version > 126)
        canFire = packet.r_u8() != 0;
}

ServerCustomZone::ServerCustomZone(const char* section) : ServerSpaceRestrictor(section)
{
    maxPower = SectionFloat(section, "max_start_power", 0.0f);
}

void ServerCustomZone::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerSpaceRestrictor::STATE_Read(packet, size);
    maxPower = packet.r_float();
    if (version < 113)
    {
        packet.r_u32(); // m_attenuation
        packet.r_u32(); // m_period
    }
    if (version > 102)
        ownerId = packet.r_u32();
    if (version > 105)
    {
        enabledTime = packet.r_u32();
        disabledTime = packet.r_u32();
    }
    if (version > 106)
        startTimeShift = packet.r_u32();
}

void ServerAnomalousZone::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerCustomZone::STATE_Read(packet, size);
    if (version > 21)
    {
        offlineInteractiveRadius = packet.r_float();
        artefactSpawnCount = packet.r_u16();
        artefactPositionOffset = packet.r_u32();
    }
}

void ServerTorridZone::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerCustomZone::STATE_Read(packet, size);
    motion_read(packet);
}

ServerZoneVisual::ServerZoneVisual(const char* section) : ServerAnomalousZone(section)
{
    visualName = SectionString(section, "visual", "");
}

void ServerZoneVisual::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerAnomalousZone::STATE_Read(packet, size);
    visual_read(packet, version);
    startupAnimation = packet.r_stringZ();
    attackAnimation = packet.r_stringZ();
}

void ServerTeamBaseZone::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerSpaceRestrictor::STATE_Read(packet, size);
    team = packet.r_u32();
}

// ---------------------------------------------------------------------------------------------
// Physics objects, lamps, ladders, boxes, helicopters

ServerObjectPhysic::ServerObjectPhysic(const char* section) : ServerDynamicObjectVisual(section)
{
    mass = SectionFloat(section, "mass", 10.0f);
    fixedBones = SectionString(section, "fixed_bones", "");
}

void ServerObjectPhysic::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeObjectPhysic::STATE_Read
    if (version >= 14)
        ServerDynamicObjectVisual::STATE_Read(packet, size);
    if (version >= 64)
        skeleton_read(packet);
    type = packet.r_u32();
    mass = packet.r_float();
    if (version > 9)
        fixedBones = packet.r_stringZ();
    if (version < 65 && version > 28)
        startupAnimation = packet.r_stringZ();
    if (version < 64)
    {
        if (version > 39)
            skeletonFlags = packet.r_u8();
        if (version > 56)
            sourceId = packet.r_u16();
    }
}

void ServerObjectHangingLamp::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeObjectHangingLamp::STATE_Read
    if (version > 20)
        ServerDynamicObjectVisual::STATE_Read(packet, size);
    if (version >= 69)
        skeleton_read(packet);
    if (version < 32)
        visual_read(packet, version);
    if (version < 49)
        return; // the earliest builds' layout: not in the released games
    color = packet.r_u32();
    brightness = packet.r_float();
    colorAnimator = packet.r_stringZ();
    range = packet.r_float();
    lampFlags = packet.r_u16();
    startupAnimation = packet.r_stringZ();
    fixedBones = packet.r_stringZ();
    health = packet.r_float();
    if (version > 55)
    {
        virtualSize = packet.r_float();
        ambientRadius = packet.r_float();
        ambientPower = packet.r_float();
        ambientTexture = packet.r_stringZ();
        lightTexture = packet.r_stringZ();
        lightMainBone = packet.r_stringZ();
        spotConeAngle = packet.r_float();
        glowTexture = packet.r_stringZ();
        glowRadius = packet.r_float();
    }
    lightAmbientBone = version > 96 ? packet.r_stringZ() : lightMainBone;
    if (version > 118)
    {
        volumetricQuality = packet.r_float();
        volumetricIntensity = packet.r_float();
        volumetricDistance = packet.r_float();
    }
}

void ServerObjectBreakable::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    health = packet.r_float();
}

void ServerObjectClimable::STATE_Read(NetPacket& packet, uint16_t size)
{
    // Shadow of Chernobyl's ladders (118) end with the box; Call of Pripyat's (128) name their material.
    ServerDynamicObject::STATE_Read(packet, size);
    cform_read(packet);
    if (version > 124)
        material = packet.r_stringZ();
}

void ServerInventoryBox::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    if (version >= 128)
    {
        canTake = packet.r_u8() != 0;
        closed = packet.r_u8() != 0;
        tipText = packet.r_stringZ();
    }
}

void ServerCar::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeCar::STATE_Read
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    if (version > 65)
        skeleton_read(packet);
    if (version > 52)
        health = packet.r_float();
}

void ServerHelicopter::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    motion_read(packet);
    skeleton_read(packet);
    heliStartupAnimation = packet.r_stringZ();
    engineSound = packet.r_stringZ();
}

// ---------------------------------------------------------------------------------------------
// Items

void ServerInventoryItem::item_read(NetPacket& packet, uint16_t version)
{
    // CSE_ALifeInventoryItem::STATE_Read
    if (version > 52)
        condition = packet.r_float();
    if (version > 123)
    {
        const uint32_t count = packet.r_u32();
        upgrades.clear();
        for (uint32_t i = 0; i < count && !packet.Overrun(); ++i)
            upgrades.push_back(packet.r_stringZ());
    }
}

void ServerItem::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    item_read(packet, version);
}

ServerItemAmmo::ServerItemAmmo(const char* section) : ServerItem(section)
{
    boxSize = static_cast<uint16_t>(SectionInt(section, "box_size", 0));
    elapsed = boxSize;
}

void ServerItemAmmo::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItem::STATE_Read(packet, size);
    elapsed = packet.r_u16();
}

ServerItemWeapon::ServerItemWeapon(const char* section) : ServerItem(section)
{
    ammoMagazineSize = static_cast<uint16_t>(SectionInt(section, "ammo_mag_size", 0));
    ammoCurrent = 90;
}

void ServerItemWeapon::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItem::STATE_Read(packet, size);
    ammoCurrent = packet.r_u16();
    ammoElapsed = packet.r_u16();
    weaponState = packet.r_u8();
    if (version > 40)
        addonFlags = packet.r_u8();
    if (version > 46)
        ammoType = packet.r_u8();
    if (version > 122)
        zoom = packet.r_u8() != 0;
}

void ServerItemWeaponMagazinedWGl::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItemWeaponMagazined::STATE_Read(packet, size); // the grenade mode travels in the update packet
}

void ServerItemTorch::STATE_Read(NetPacket& packet, uint16_t size)
{
    if (version > 20)
    {
        ServerItem::STATE_Read(packet, size);
        if (version < 48)
        {
            packet.r_u32(); // the old torch's colour
            packet.r_float();
            packet.r_stringZ();
            packet.r_float();
        }
    }
}

void ServerItemDetector::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItem::STATE_Read(packet, size);
    if (version < 20)
        packet.r_u16();
}

void ServerItemPda::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItem::STATE_Read(packet, size);
    if (version > 58)
        originalOwner = packet.r_u16();
    if (version > 89)
    {
        if (version < 98)
        {
            packet.r_s32();
            packet.r_s32();
        }
        else
        {
            specificCharacter = packet.r_stringZ();
            infoPortion = packet.r_stringZ();
        }
    }
}

void ServerItemDocument::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerItem::STATE_Read(packet, size);
    if (version < 98)
        packet.r_u16();
    else
        document = packet.r_stringZ();
}

// ---------------------------------------------------------------------------------------------
// Creatures

ServerCreatureAbstract::ServerCreatureAbstract(const char* section) : ServerDynamicObjectVisual(section) {}

void ServerCreatureAbstract::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeCreatureAbstract::STATE_Read
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    team = packet.r_u8();
    squad = packet.r_u8();
    group = packet.r_u8();
    if (version > 18)
        health = packet.r_float();
    if (version < 32)
        visual_read(packet, version);
    if (version > 87)
    {
        for (std::vector<uint16_t>* list : {&dynamicOutRestrictions, &dynamicInRestrictions})
        {
            const uint32_t count = packet.r_u32();
            list->clear();
            for (uint32_t i = 0; i < count && !packet.Overrun(); ++i)
                list->push_back(packet.r_u16());
        }
    }
    if (version > 94)
        killerId = packet.r_u16();
    if (version > 115)
        gameDeathTime = packet.r_u64();
}

ServerMonsterAbstract::ServerMonsterAbstract(const char* section) : ServerCreatureAbstract(section)
{
    goingSpeed = SectionFloat(section, "going_speed", 0.0f);
    currentSpeed = goingSpeed;
    monsterRank = SectionInt(section, "rank", 0);
}

void ServerMonsterAbstract::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeMonsterAbstract::STATE_Read: the restrictors it keeps out of and inside, its smart
    // terrain and whether it has reached its task. Its place on the game graph (the next and
    // previous vertices, the distances) travels in the update packet (UPDATE_Read).
    ServerCreatureAbstract::STATE_Read(packet, size);
    outSpaceRestrictors = packet.r_stringZ();
    if (version > 72)
        inSpaceRestrictors = packet.r_stringZ();
    if (version > 73)
        smartTerrainId = packet.r_u16();
    if (version > 83)
        taskReached = packet.r_u8() != 0;
}

void ServerTraderAbstract::trader_read(NetPacket& packet, uint16_t version)
{
    // CSE_ALifeTraderAbstract::STATE_Read
    if (version <= 19)
        return;
    money = packet.r_u32();
    if (version < 36)
        packet.r_stringZ(); // the old trader's shop section
    if (version > 75)
        specificCharacter = packet.r_stringZ();
    if (version > 77)
        traderFlags = packet.r_u32();
    if (version > 95)
        characterProfile = packet.r_stringZ();
    if (version > 85)
        communityIndex = packet.r_s32();
    if (version > 86)
    {
        rank = packet.r_s32();
        reputation = packet.r_s32();
    }
    if (version > 104)
        characterName = packet.r_stringZ();
    if (version > 124)
    {
        deadBodyCanTake = packet.r_u8() != 0;
        deadBodyClosed = packet.r_u8() != 0;
    }
}

ServerHumanAbstract::ServerHumanAbstract(const char* section) : ServerMonsterAbstract(section)
{
    characterProfile = SectionString(section, "character_profile", "default");
}

void ServerHumanAbstract::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeHumanAbstract::STATE_Read: the trader's part, the monster's, then the equipment and
    // main weapon preferences (two lists of bytes; still written by Shadow of Chernobyl's and
    // Clear Sky's spawn versions, 118 and 124).
    trader_read(packet, version);
    ServerMonsterAbstract::STATE_Read(packet, size);
    if (version > 19)
    {
        for (std::vector<uint8_t>* list : {&equipmentPreferences, &mainWeaponPreferences})
        {
            const uint32_t count = packet.r_u32();
            list->clear();
            for (uint32_t i = 0; i < count && !packet.Overrun(); ++i)
                list->push_back(packet.r_u8());
        }
    }
}

void ServerHumanStalker::STATE_Read(NetPacket& packet, uint16_t size)
{
    // Neither Shadow of Chernobyl's (118) nor Clear Sky's (124) spawn data has the start dialog.
    ServerHumanAbstract::STATE_Read(packet, size);
    skeleton_read(packet);
    if (version > 124)
        startDialog = packet.r_stringZ();
}

void ServerMonsterBase::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerMonsterAbstract::STATE_Read(packet, size);
    skeleton_read(packet);
    if (version >= 68)
        specObjectId = packet.r_u16();
}

void ServerMonsterZombie::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerMonsterAbstract::STATE_Read(packet, size);
    eyeFov = packet.r_float();
    eyeRange = packet.r_float();
    minRange = packet.r_float();
    maxRange = packet.r_float();
    attackSpeed = packet.r_float();
    maxPursuitRadius = packet.r_float();
    maxHomeRadius = packet.r_float();
    hitPower = packet.r_float();
    hitInterval = packet.r_u16();
    attackDistance = packet.r_float();
    attackAngle = packet.r_float();
}

void ServerMonsterRat::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerMonsterAbstract::STATE_Read(packet, size);
    item_read(packet, version);
}

ServerTrader::ServerTrader(const char* section) : ServerDynamicObjectVisual(section)
{
    characterProfile = SectionString(section, "character_profile", "default");
}

void ServerTrader::STATE_Read(NetPacket& packet, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(packet, size);
    trader_read(packet, version);
    if (version > 35 && version < 118)
        packet.r_u32(); // the old trader's organization
}

ServerCreatureActor::ServerCreatureActor(const char* section) : ServerCreatureAbstract(section)
{
    characterProfile = SectionString(section, "character_profile", "default");
    community = "actor";
}

void ServerCreatureActor::STATE_Read(NetPacket& packet, uint16_t size)
{
    // CSE_ALifeCreatureActor::STATE_Read
    ServerCreatureAbstract::STATE_Read(packet, size);
    trader_read(packet, version);
    if (version > 91)
        skeleton_read(packet);
    if (version > 88)
        holderId = packet.r_u16();
}

// ---------------------------------------------------------------------------------------------
// Squads

bool ServerOnlineOfflineGroup::register_member(uint16_t memberId)
{
    Engine* engine = Engine::Current();
    ALifeSimulator* alife = engine ? engine->ALife() : nullptr;
    auto* member = alife ? dynamic_cast<ServerMonsterAbstract*>(alife->Object(memberId)) : nullptr;
    if (!member)
    {
        if (engine)
            engine->Log(LogLevel::Error, "The squad " + nameReplace + " can't take member " + std::to_string(memberId) + ": not a creature in alife()");
        return false;
    }
    member->groupId = id;
    members[memberId] = member;
    return true;
}

void ServerOnlineOfflineGroup::unregister_member(uint16_t memberId)
{
    auto it = members.find(memberId);
    if (it == members.end())
        return;
    if (it->second)
        it->second->groupId = 0xFFFF;
    members.erase(it);
}

uint16_t ServerOnlineOfflineGroup::commander_id() const
{
    // CSE_ALifeOnlineOfflineGroup::commander_id: the first member (by id) still alive.
    for (const auto& [memberId, member] : members)
        if (member && member->alive())
            return memberId;
    return 0xFFFF;
}

// ---------------------------------------------------------------------------------------------

SmartTerrainTask::SmartTerrainTask(const char* patrolPath, uint32_t pointIndex) : gameVertexId(0xFFFF), levelVertexId(0xFFFFFFFFu)
{
    Engine* engine = Engine::Current();
    const AllSpawn* spawns = engine ? engine->Spawns() : nullptr;
    const PatrolPath* path = spawns && patrolPath ? spawns->Patrol(patrolPath) : nullptr;
    if (!path || pointIndex >= path->points.size())
        throw std::runtime_error(std::string("CALifeSmartTerrainTask: no patrol path ") + (patrolPath ? patrolPath : "nil") + " with a point " + std::to_string(pointIndex));
    gameVertexId = path->points[pointIndex].gameVertexId;
    levelVertexId = path->points[pointIndex].levelVertexId;
}

Fvector SmartTerrainTask::position() const
{
    Engine* engine = Engine::Current();
    float p[3] = {0.0f, 0.0f, 0.0f};
    if (engine)
    {
        ai::AiGraphs& graphs = engine->Graphs();
        const ai::LevelGraph* level = engine->LevelName().empty() ? nullptr : graphs.Level(engine->LevelName());
        const ai::GameGraph* game = graphs.Game();
        if (game && game->ValidVertexId(gameVertexId) && level && level->ValidVertexId(levelVertexId) &&
            game->Vertices()[gameVertexId].levelId == graphs.LevelId(engine->LevelName()))
            level->Position(levelVertexId, p);
        else if (game && game->ValidVertexId(gameVertexId))
            std::memcpy(p, game->Vertices()[gameVertexId].levelPoint, sizeof p);
    }
    return Fvector().set(p[0], p[1], p[2]);
}

std::unique_ptr<ServerDynamicObject> MakeEngineServerObject(const std::string& clsidText, const char* section)
{
    // CObjectFactory's server classes (object_factory_register.cpp), by the class id's text.
    struct Entry
    {
        const char* clsid;
        std::unique_ptr<ServerDynamicObject> (*make)(const char*);
    };
    static const Entry table[] = {
        {"O_ACTOR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerCreatureActor>(s); }},
        {"AI_STL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerHumanStalker>(s); }},
        {"AI_TRADE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerTrader>(s); }},
        {"AI_FLESH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_HIMER", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_DOG_R", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_DOG_B", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_DOG_P", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_DOG_F", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerPsyDogPhantom>(s); }},
        {"AI_BLOOD", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_BOAR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_BURER", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_GIANT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_CONTR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_POLTR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_ZOM", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_FRACT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_SNORK", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_CAT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_TUSH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterBase>(s); }},
        {"AI_RAT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerMonsterRat>(s); }},
        {"AI_CROW", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerCreatureCrow>(s); }},
        {"ON_OFF_G", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerOnlineOfflineGroup>(s); }},
        {"C_HLCPTR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerHelicopter>(s); }},
        {"C_NIVA", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerCar>(s); }},
        {"SCRPTCAR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerCar>(s); }},
        {"ARTEFACT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemArtefact>(s); }},
        {"W_KNIFE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeapon>(s); }},
        {"W_BM16", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponShotgun>(s); }},
        {"W_SHOTGN", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponShotgun>(s); }},
        {"W_RG6", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponShotgun>(s); }},
        {"W_AK74", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazinedWGl>(s); }},
        {"W_GROZA", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazinedWGl>(s); }},
        {"W_WMAGGL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazinedWGl>(s); }},
        {"W_WMAGAZ", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_FN2000", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_LR300", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_HPSA", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_PM", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_FORT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_BINOC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_SVD", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_SVU", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_RPG7", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_VAL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_VINT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_WALTHR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"W_USP45", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemWeaponMagazined>(s); }},
        {"AMMO", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemAmmo>(s); }},
        {"A_VOG25", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemAmmo>(s); }},
        {"A_OG7B", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemAmmo>(s); }},
        {"A_M209", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemAmmo>(s); }},
        {"W_SCOPE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"W_SILENC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"W_GLAUNC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_BOLT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemBolt>(s); }},
        {"II_MEDKI", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_BANDG", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_ANTIR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_FOOD", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_BOTTL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_ATTCH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"II_EXPLO", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemExplosive>(s); }},
        {"II_DOC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemDocument>(s); }},
        {"EQU_SCIE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemCustomOutfit>(s); }},
        {"EQU_STLK", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemCustomOutfit>(s); }},
        {"EQU_MLTR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemCustomOutfit>(s); }},
        {"EQU_EXO", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemCustomOutfit>(s); }},
        {"EQ_HLMET", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemHelmet>(s); }},
        {"G_F1", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemGrenade>(s); }},
        {"G_RGD5", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemGrenade>(s); }},
        {"G_RPG7", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemGrenade>(s); }},
        {"G_FAKE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemGrenade>(s); }},
        {"D_SIMDET", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemDetector>(s); }},
        {"D_ADVANC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemDetector>(s); }},
        {"D_ELITE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemDetector>(s); }},
        {"D_SCIENT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemDetector>(s); }},
        {"D_TORCH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemTorch>(s); }},
        {"D_PDA", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItemPda>(s); }},
        {"D_FLARE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerItem>(s); }},
        {"Z_ZONE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerCustomZone>(s); }},
        {"Z_MBALD", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_MINCER", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_ACIDF", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_GALANT", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_RADIO", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_RUSTYH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_DEAD", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_NOGRAV", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_CFIRE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerAnomalousZone>(s); }},
        {"Z_BFUZZ", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerZoneVisual>(s); }},
        {"Z_AMEBA", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerZoneVisual>(s); }},
        {"Z_TORRID", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerTorridZone>(s); }},
        {"Z_TEAMBS", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerTeamBaseZone>(s); }},
        {"LVLCHNGR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerLevelChanger>(s); }},
        {"LVL_CHNG", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerLevelChanger>(s); }}, // Shadow of Chernobyl's, an engine class there
        {"SCRIPTZN", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerSpaceRestrictor>(s); }},
        {"SPACE_RS", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerSpaceRestrictor>(s); }},
        {"SMRTZONE", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerSmartZone>(s); }},
        {"SMRTCOVR", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerSmartCover>(s); }},
        {"O_SEARCH", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectProjector>(s); }},
        {"O_HLAMP", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectHangingLamp>(s); }},
        {"O_PHYSIC", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectPhysic>(s); }},
        {"P_DSTRBL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectPhysic>(s); }},
        {"O_BRKBL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectBreakable>(s); }},
        {"O_CLMBL", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerObjectClimable>(s); }},
        {"O_INVBOX", [](const char* s) -> std::unique_ptr<ServerDynamicObject> { return std::make_unique<ServerInventoryBox>(s); }},
    };
    std::string text = clsidText;
    while (!text.empty() && text.back() == ' ')
        text.pop_back();
    for (const Entry& entry : table)
        if (text == entry.clsid)
            return entry.make(section);
    return nullptr;
}
} // namespace noolith::script
