// The server entities' reading (OpenXRay xrServerEntities: xrServer_Object_Base.cpp,
// xrServer_Objects.cpp, xrServer_Objects_ALife.cpp, xrServer_Objects_ALife_Monsters.cpp,
// xrServer_Objects_ALife_Items.cpp, xrServer_Objects_Alife_Smartcovers.cpp) and NET_Packet
// (xrCore/NET_utils.cpp).

#include "Compiler.h"

#include "ServerObjects.h"
#include "ALife.h"
#include "NoolithData/Ini.h"
#include "ObjectFactory.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

namespace noolith::script
{
namespace
{
ServerConfig gConfig;

const std::string* ConfigLine(const std::string& section, const char* line)
{
    return gConfig.system ? gConfig.system->ReadString(section, line) : nullptr;
}

std::string Unquote(std::string s)
{
    while (!s.empty() && (s.front() == ' ' || s.front() == '"'))
        s.erase(s.begin());
    while (!s.empty() && (s.back() == ' ' || s.back() == '"'))
        s.pop_back();
    return s;
}

template <typename T>
void ReadVector(NetPacket& p, std::vector<T>& out)
{
    const uint32_t count = p.r_u32();
    out.clear();
    for (uint32_t i = 0; i < count && !p.failed; ++i)
        out.push_back(p.Get<T>());
}

constexpr float kPi2 = 6.28318530718f;
} // namespace

ServerConfig& CurrentServerConfig() { return gConfig; }

// ---- NetPacket --------------------------------------------------------------------------------

Fvector NetPacket::r_vec3()
{
    Fvector v;
    v.x = r_float();
    v.y = r_float();
    v.z = r_float();
    return v;
}

std::string NetPacket::r_stringZ()
{
    std::string s;
    while (readPos < data.size() && data[readPos] != 0)
        s.push_back(static_cast<char>(data[readPos++]));
    if (readPos < data.size())
        ++readPos;
    else
        failed = true;
    return s;
}

float NetPacket::r_float_q16(float min, float max)
{
    const uint16_t v = r_u16();
    return static_cast<float>(v) * (max - min) / 65535.0f + min;
}

float NetPacket::r_float_q8(float min, float max)
{
    const uint8_t v = r_u8();
    return static_cast<float>(v) / 255.0f * (max - min) + min;
}

float NetPacket::r_angle16() { return r_float_q16(0.0f, kPi2); }
float NetPacket::r_angle8() { return r_float_q8(0.0f, kPi2); }

Fvector NetPacket::r_dir()
{
    // pvDecompress: a direction packed in 16 bits; kept as its raw bits' approximation (an up vector).
    r_u16();
    Fvector v;
    v.set(0.0f, 1.0f, 0.0f);
    return v;
}

Fvector NetPacket::r_sdir()
{
    Fvector d = r_dir();
    const float s = r_float();
    d.x *= s;
    d.y *= s;
    d.z *= s;
    return d;
}

void NetPacket::r_skip(size_t bytes)
{
    if (readPos + bytes > data.size())
    {
        failed = true;
        readPos = data.size();
        return;
    }
    readPos += bytes;
}

uint16_t NetPacket::r_begin()
{
    readPos = 0;
    return r_u16();
}

void NetPacket::w_begin(uint16_t type)
{
    data.clear();
    readPos = 0;
    w_u16(type);
}

void NetPacket::w_vec3(const Fvector& v)
{
    w_float(v.x);
    w_float(v.y);
    w_float(v.z);
}

void NetPacket::w_stringZ(const char* text)
{
    const char* t = text ? text : "";
    data.insert(data.end(), t, t + std::strlen(t));
    data.push_back(0);
}

void NetPacket::w_float_q16(float v, float min, float max)
{
    const float k = std::clamp((v - min) / (max - min), 0.0f, 1.0f);
    w_u16(static_cast<uint16_t>(std::lround(k * 65535.0f)));
}

void NetPacket::w_float_q8(float v, float min, float max)
{
    const float k = std::clamp((v - min) / (max - min), 0.0f, 1.0f);
    w_u8(static_cast<uint8_t>(std::lround(k * 255.0f)));
}

void NetPacket::w_angle16(float v) { w_float_q16(std::fmod(std::fmod(v, kPi2) + kPi2, kPi2), 0.0f, kPi2); }
void NetPacket::w_angle8(float v) { w_float_q8(std::fmod(std::fmod(v, kPi2) + kPi2, kPi2), 0.0f, kPi2); }
void NetPacket::w_dir(const Fvector&) { w_u16(0); }

void NetPacket::w_sdir(const Fvector& v)
{
    w_dir(v);
    w_float(std::sqrt(v.x * v.x + v.y * v.y + v.z * v.z));
}

void NetPacket::w_chunk_open8(uint32_t& position)
{
    position = w_tell();
    w_u8(0);
}

void NetPacket::w_chunk_close8(uint32_t position)
{
    if (position < data.size())
        data[position] = static_cast<uint8_t>(data.size() - position - 1);
}

void NetPacket::w_chunk_open16(uint32_t& position)
{
    position = w_tell();
    w_u16(0);
}

void NetPacket::w_chunk_close16(uint32_t position)
{
    if (position + 1 < data.size())
    {
        const uint16_t size = static_cast<uint16_t>(data.size() - position - 2);
        std::memcpy(data.data() + position, &size, 2);
    }
}

SmartTerrainTask::SmartTerrainTask(const char* patrolPath, uint32_t point) : patrol(patrolPath ? patrolPath : ""), patrolPoint(point)
{
    if (gConfig.patrolPoint)
        gConfig.patrolPoint(patrol, point, gameVertexId, levelVertexId, taskPosition);
}

Fvector SmartTerrainTask::position() const
{
    if (!patrol.empty() || !gConfig.vertexPosition)
        return taskPosition;
    Fvector p;
    gConfig.vertexPosition(gameVertexId, levelVertexId, p);
    return p;
}

// ---- CSE_Abstract, CSE_ALifeObject ------------------------------------------------------------

ServerAbstract::ServerAbstract(const char* section) : sectionName(section ? section : "")
{
    if (const std::string* c = ConfigLine(sectionName, "class"))
        classId = MakeClsid(Unquote(*c));
    // CSE_Abstract: the section's custom_data file is the object's own until its spawn says otherwise.
    if (const std::string* file = ConfigLine(sectionName, "custom_data"); file && gConfig.readConfig)
        gConfig.readConfig(Unquote(*file), customData);
}

ServerAbstract::~ServerAbstract() = default;

void ServerAbstract::STATE_Read(NetPacket&, uint16_t) {}
void ServerAbstract::STATE_Write(NetPacket&) {}
void ServerAbstract::UPDATE_Read(NetPacket&) {}
void ServerAbstract::UPDATE_Write(NetPacket&) {}

ServerALifeObject::ServerALifeObject(const char* section) : ServerAbstract(section)
{
    flags = 0xFFFFFFFFu & ~OfflineNoMove;
}

void ServerALifeObject::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerAbstract::STATE_Read(p, size);
    if (version >= 1)
    {
        if (version > 24)
        {
            if (version < 83)
                p.r_float(); // spawn probability
        }
        else
            p.r_u8();
        if (version < 83)
            p.r_u32();
        if (version < 4)
            p.r_u16();
        gameVertexId = p.r_u16();
        distance = p.r_float();
    }
    if (version >= 4)
        directControl = p.r_u32() != 0;
    if (version >= 8)
        levelVertexId = p.r_u32();
    if (version > 22 && version <= 79)
        p.r_u16(); // spawn id
    if (version > 23 && version < 84)
        p.r_stringZ(); // spawn control
    if (version > 49)
        flags = p.r_u32();
    if (version > 57)
    {
        customData = p.r_stringZ();
        spawnIni.reset();
    }
    if (version > 61)
        storyId = p.r_u32();
    if (version > 111)
        spawnStoryId = p.r_u32();
}

void ServerALifeObject::STATE_Write(NetPacket& p)
{
    p.w_u16(gameVertexId);
    p.w_float(distance);
    p.w_u32(directControl ? 1u : 0u);
    p.w_u32(levelVertexId);
    p.w_u32(flags);
    p.w_stringZ(customData.c_str());
    p.w_u32(storyId);
    p.w_u32(spawnStoryId);
}

// ---- visuals, skeletons, shapes ---------------------------------------------------------------

ServerDynamicObjectVisual::ServerDynamicObjectVisual(const char* section) : ServerDynamicObject(section)
{
    if (const std::string* v = ConfigLine(sectionName, "visual"))
        visualName = Unquote(*v);
}

void ServerDynamicObjectVisual::ReadVisual(NetPacket& p)
{
    // CSE_Visual::visual_read
    visualName = p.r_stringZ();
    if (version > 103)
        visualFlags = p.r_u8();
}

void ServerDynamicObjectVisual::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObject::STATE_Read(p, size);
    if (version > 31)
        ReadVisual(p);
}

void ServerSkeleton::Read(NetPacket& p, ServerDynamicObjectVisual& visual)
{
    // CSE_PHSkeleton::STATE_Read
    visual.startupAnimation = p.r_stringZ();
    skeletonFlags = p.r_u8();
    sourceId = p.r_u16();
    if (skeletonFlags & (1u << 2)) // flSavedData: SPHBonesData::net_Load
    {
        p.r_u64();
        p.r_u16();
        p.r_vec3();
        p.r_vec3();
        const uint16_t bones = p.r_u16();
        p.r_skip(static_cast<size_t>(bones) * 8u);
    }
}

void ServerShape::ReadShapes(NetPacket& p)
{
    // CSE_Shape::cform_read
    shapes.clear();
    for (uint8_t count = p.r_u8(); count && !p.failed; --count)
    {
        Shape s;
        s.type = p.r_u8();
        if (s.type == 0)
            for (float& f : s.sphere)
                f = p.r_float();
        else
            for (float& f : s.box)
                f = p.r_float();
        shapes.push_back(s);
    }
}

// ---- creatures --------------------------------------------------------------------------------

ServerCreatureAbstract::ServerCreatureAbstract(const char* section) : ServerDynamicObjectVisual(section) {}

void ServerCreatureAbstract::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    team = p.r_u8();
    squad = p.r_u8();
    group = p.r_u8();
    if (version > 18)
        health = p.r_float();
    if (version < 115)
        health /= 100.0f;
    if (version < 32)
        ReadVisual(p);
    if (version > 87)
    {
        ReadVector(p, dynamicOutRestrictions);
        ReadVector(p, dynamicInRestrictions);
    }
    if (version > 94)
        killerId = p.r_u16();
    torso.y = angle.x; // pitch
    torso.x = angle.y; // yaw
    if (version > 115)
        gameDeathTime = p.r_u64();
}

void ServerCreatureAbstract::UPDATE_Read(NetPacket& p)
{
    ServerDynamicObjectVisual::UPDATE_Read(p);
    health = p.r_float();
    p.r_u32(); // timestamp
    p.r_u8();  // flags
    position = p.r_vec3();
    p.r_float(); // model yaw
    torso.x = p.r_float();
    torso.y = p.r_float();
    torso.z = p.r_float();
    team = p.r_u8();
    squad = p.r_u8();
    group = p.r_u8();
}

bool ServerCreatureAbstract::can_switch_offline() const { return ServerDynamicObjectVisual::can_switch_offline() && health > 0.0f; }

void ServerCreatureAbstract::on_death(ServerAbstract* killer)
{
    (void)killer;
    gameDeathTime = simulator ? simulator->GameTime() : 0;
    health = -1.0f;
}

void ServerTraderAbstract::InitTrader(const std::string& section)
{
    if (const std::string* m = ConfigLine(section, "money"))
        money = static_cast<uint32_t>(std::strtoul(m->c_str(), nullptr, 10));
    const std::string* profile = ConfigLine(section, "character_profile");
    characterProfile = profile ? Unquote(*profile) : "default";
}

void ServerTraderAbstract::ReadTrader(NetPacket& p, uint16_t version)
{
    // CSE_ALifeTraderAbstract::STATE_Read
    if (version > 19)
    {
        if (version < 108)
            p.r_u32();
        if (version < 36)
        {
            std::vector<uint16_t> unused;
            ReadVector(p, unused);
        }
        if (version > 62)
            money = p.r_u32();
        if (version > 75 && version < 98)
            p.r_s32();
        else if (version >= 98)
            specificCharacter = p.r_stringZ();
        if (version > 77)
            traderFlags = p.r_u32();
        if (version > 81 && version < 96)
            p.r_s32();
        else if (version > 95)
            characterProfile = p.r_stringZ();
        if (version > 85)
            communityIndex = p.r_s32();
        if (version > 86)
        {
            traderRank = p.r_s32();
            traderReputation = p.r_s32();
        }
        if (version > 104)
            characterName = p.r_stringZ();
    }
    if (version > 124)
    {
        deadBodyCanTake = p.r_u8() == 1;
        deadBodyClosed = p.r_u8() == 1;
    }
}

void AddTerrainMasks(std::vector<TerrainMask>& masks, const std::string& line)
{
    // setup_location_types_line: whole groups of four; nothing at all is a mask that takes anything.
    const uint32_t n = ItemCount(line) / 4 * 4;
    if (n == 0)
    {
        masks.push_back({255, 255, 255, 255});
        return;
    }
    for (uint32_t i = 0; i < n; i += 4)
    {
        TerrainMask mask;
        for (uint32_t j = 0; j < 4; ++j)
            mask[j] = static_cast<uint8_t>(std::atoi(GetItem(line, i + j).c_str()));
        masks.push_back(mask);
    }
}

ServerMonsterAbstract::ServerMonsterAbstract(const char* section) : ServerCreatureAbstract(section)
{
    // CSE_ALifeMonsterAbstract's constructor
    if (const std::string* rank = ConfigLine(sectionName, "rank"))
        monsterRank = std::atoi(rank->c_str());
    if (const std::string* speed = ConfigLine(sectionName, "going_speed"))
        travelSpeed = levelTravelSpeed = static_cast<float>(std::atof(speed->c_str()));
    if (const std::string* speed = ConfigLine(sectionName, "current_level_going_speed"))
        levelTravelSpeed = static_cast<float>(std::atof(speed->c_str()));
    if (const std::string* t = ConfigLine(sectionName, "terrain"))
    {
        // setup_location_types: a section of masks, else the masks themselves.
        const Ini* ini = gConfig.system;
        if (const Ini::Section* masks = ini ? ini->FindSection(Unquote(*t)) : nullptr; masks && !masks->data.empty())
        {
            // setup_location_types_section: the lines' names of four numbers each.
            for (const Ini::Item& item : masks->data)
                if (ItemCount(item.name) == 4)
                    AddTerrainMasks(terrain, item.name);
            if (terrain.empty())
                terrain.push_back({255, 255, 255, 255});
        }
        else
            AddTerrainMasks(terrain, Unquote(*t));
    }
}

void ServerMonsterAbstract::update()
{
    // CALifeMonsterBrain::update: its smart terrain's task, else nowhere (default_behaviour).
    if (!interactive() || !simulator)
        return;
    const SmartTerrainTask* task = nullptr;
    if (smartTerrainId != 0xFFFF)
        if (ServerDynamicObject* smart = simulator->Object(smartTerrainId))
            task = smart->task(this);
    simulator->MoveOffline(*this, movement, task, travelSpeed, levelTravelSpeed, terrain);
}

void ServerMonsterAbstract::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerCreatureAbstract::STATE_Read(p, size);
    if (version > 72)
    {
        outSpaceRestrictors = p.r_stringZ();
        if (version > 73)
            inSpaceRestrictors = p.r_stringZ();
    }
    if (version > 111)
        smartTerrainId = p.r_u16();
    if (version > 113)
        taskReached = p.r_u8() != 0;
}

void ServerMonsterAbstract::UPDATE_Read(NetPacket& p)
{
    ServerCreatureAbstract::UPDATE_Read(p);
    nextGraphId = p.r_u16();
    prevGraphId = p.r_u16();
    distanceFromPoint = p.r_float();
    distanceToPoint = p.r_float();
}

void ServerMonsterAbstract::on_unregister()
{
    ServerCreatureAbstract::on_unregister();
    if (groupId != 0xFFFF && simulator)
        if (ServerOnlineOfflineGroup* squad = dynamic_cast<ServerOnlineOfflineGroup*>(simulator->Object(groupId)))
            squad->unregister_member(id);
}

ServerHumanAbstract::ServerHumanAbstract(const char* section) : ServerMonsterAbstract(section) { InitTrader(sectionName); }

void ServerHumanAbstract::STATE_Read(NetPacket& p, uint16_t size)
{
    ReadTrader(p, version);
    ServerMonsterAbstract::STATE_Read(p, size);
    // CALifeHumanBrain::on_state_read reads nothing from version 110.
    if (version >= 110 && version < 112)
        smartTerrainId = p.r_u16();
}

void ServerHumanAbstract::UPDATE_Read(NetPacket& p)
{
    ServerMonsterAbstract::UPDATE_Read(p);
    if (version < 110)
    {
        p.r_u32();
        p.r_u32();
        p.r_u32();
    }
}

void ServerHumanStalker::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerHumanAbstract::STATE_Read(p, size);
    if (version > 67)
        skeleton.Read(p, *this);
    if (version > 90 && version < 111)
        p.r_u8();
}

void ServerHumanStalker::UPDATE_Read(NetPacket& p)
{
    ServerHumanAbstract::UPDATE_Read(p);
    startDialog = p.r_stringZ();
}

void ServerTrader::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    ReadTrader(p, version);
    if (version > 35 && version < 118)
        p.r_u32();
    if (version > 29 && version < 118)
        for (uint32_t i = 0, n = p.r_u32(); i < n && !p.failed; ++i)
        {
            p.r_stringZ();
            p.r_u32();
            for (uint32_t j = 0, m = p.r_u32(); j < m && !p.failed; ++j)
            {
                p.r_stringZ();
                p.r_u32();
                p.r_u32();
            }
        }
    if (version > 30 && version < 118)
        for (uint32_t i = 0, n = p.r_u32(); i < n && !p.failed; ++i)
        {
            p.r_stringZ();
            p.r_u32();
            p.r_float();
            p.r_float();
        }
}

void ServerMonsterBase::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerMonsterAbstract::STATE_Read(p, size);
    if (version >= 68)
        skeleton.Read(p, *this);
    if (version >= 109)
        specObjectId = p.r_u16();
}

ServerCreatureActor::ServerCreatureActor(const char* section) : ServerCreatureAbstract(section)
{
    flags &= ~SwitchOffline;
    InitTrader(sectionName);
}

void ServerCreatureActor::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerCreatureAbstract::STATE_Read(p, size);
    ReadTrader(p, version);
    if (version < 32)
        ReadVisual(p);
    if (version > 91)
        skeleton.Read(p, *this);
    if (version > 88)
        holderId = p.r_u16();
}

void ServerCreatureActor::UPDATE_Read(NetPacket& p)
{
    ServerCreatureAbstract::UPDATE_Read(p);
    // The rest (movement state, the physics' state) is the online actor's own.
}

// ---- restrictors and zones --------------------------------------------------------------------

ServerSpaceRestrictor::ServerSpaceRestrictor(const char* section) : ServerDynamicObject(section)
{
    flags &= ~(UseSwitches | SwitchOffline);
}

void ServerSpaceRestrictor::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObject::STATE_Read(p, size);
    ReadShapes(p);
    if (version > 74)
        restrictorType = p.r_u8();
}

void ServerLevelChanger::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerSpaceRestrictor::STATE_Read(p, size);
    if (version < 34)
    {
        p.r_u32();
        p.r_u32();
    }
    else
    {
        nextGraphId = p.r_u16();
        nextNodeId = p.r_u32();
        nextPosition = p.r_vec3();
        if (version <= 53)
            nextAngles.set(0.0f, p.r_float(), 0.0f);
        else
            nextAngles = p.r_vec3();
    }
    levelToChange = p.r_stringZ();
    levelPointToChange = p.r_stringZ();
    if (version > 116)
        silentMode = p.r_u8() != 0;
}

void ServerCustomZone::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerSpaceRestrictor::STATE_Read(p, size);
    maxPower = p.r_float();
    if (version < 113)
    {
        p.r_float();
        p.r_u32();
    }
    if (version > 66 && version < 118)
        p.r_u32();
    if (version > 102)
        ownerId = p.r_u32();
    if (version > 105)
    {
        enabledTime = p.r_u32();
        disabledTime = p.r_u32();
    }
    if (version > 106)
        startTimeShift = p.r_u32();
}

void ServerAnomalousZone::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerCustomZone::STATE_Read(p, size);
    if (version > 21)
    {
        offlineInteractiveRadius = p.r_float();
        if (version < 113)
        {
            p.r_float();
            for (uint16_t i = 0, n = p.r_u16(); i < n && !p.failed; ++i)
            {
                p.r_stringZ();
                if (version > 26)
                    p.r_float();
                else
                    p.r_u32();
            }
        }
    }
    if (version > 25)
    {
        artefactSpawnCount = p.r_u16();
        artefactPositionOffset = p.r_u32();
    }
    if (version < 67 && version > 27)
        p.r_u32();
    if (version > 38 && version < 113)
        p.r_float();
    if (version > 78 && version < 113)
    {
        p.r_float();
        p.r_float();
        p.r_float();
    }
    if (version == 102)
        p.r_u32();
}

void ServerZoneVisual::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerAnomalousZone::STATE_Read(p, size);
    visualName = p.r_stringZ();
    if (version > 103)
        p.r_u8();
    startupAnimation = p.r_stringZ();
    attackAnimation = p.r_stringZ();
}

void ServerTorridZone::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerCustomZone::STATE_Read(p, size);
    motionName = p.r_stringZ();
}

// ---- groups and covers ------------------------------------------------------------------------

void ServerOnlineOfflineGroup::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObject::STATE_Read(p, size);
    ReadVector(p, members);
}

void ServerOnlineOfflineGroup::register_member(uint16_t memberId)
{
    if (std::find(members.begin(), members.end(), memberId) != members.end())
        return;
    members.push_back(memberId);
    if (!simulator)
        return;
    simulator->OnGroupMember(this, memberId, true);
    // The first member gives the squad its place and pace.
    if (members.size() == 1)
        if (const ServerMonsterAbstract* first = dynamic_cast<const ServerMonsterAbstract*>(simulator->Object(memberId)))
        {
            position = first->position;
            levelVertexId = first->levelVertexId;
            gameVertexId = first->gameVertexId;
            goingSpeed = first->travelSpeed;
            levelGoingSpeed = first->levelTravelSpeed;
        }
}

void ServerOnlineOfflineGroup::update()
{
    if (!simulator)
        return;
    // Online, the squad is where its commander is.
    if (online && !members.empty())
        if (const ServerDynamicObject* commander = simulator->Object(members.front()))
        {
            position = commander->position;
            levelVertexId = commander->levelVertexId;
            gameVertexId = commander->gameVertexId;
        }
    if (online || members.empty()) // bfActive
        return;
    simulator->MoveOffline(*this, movement, get_current_task(), goingSpeed, levelGoingSpeed, terrain);
    for (uint16_t id : members)
        if (ServerDynamicObject* member = simulator->Object(id))
        {
            member->position = position;
            member->levelVertexId = levelVertexId;
            member->gameVertexId = gameVertexId;
        }
}

void ServerOnlineOfflineGroup::unregister_member(uint16_t memberId)
{
    members.erase(std::remove(members.begin(), members.end(), memberId), members.end());
    if (simulator)
        simulator->OnGroupMember(this, memberId, false);
}

void ServerSmartCover::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObject::STATE_Read(p, size);
    ReadShapes(p);
    coverDescription = p.r_stringZ();
    holdPositionTime = p.r_float();
    if (version >= 120)
    {
        enterMinEnemyDistance = p.r_float();
        exitMinEnemyDistance = p.r_float();
    }
    if (version >= 122)
        isCombatCover = p.r_u8() != 0;
    if (version >= 128)
        canFire = p.r_u8() != 0;
    else
        canFire = isCombatCover;
}

// ---- level objects ----------------------------------------------------------------------------

void ServerObjectPhysic::STATE_Read(NetPacket& p, uint16_t size)
{
    if (version >= 14)
    {
        if (version >= 16)
        {
            ServerDynamicObjectVisual::STATE_Read(p, size);
            if (version < 32)
                ReadVisual(p);
        }
        else
        {
            ServerALifeObject::STATE_Read(p, size);
            ReadVisual(p);
        }
    }
    if (version >= 64)
        skeleton.Read(p, *this);
    type = p.r_u32();
    mass = p.r_float();
    if (version > 9)
        fixedBones = p.r_stringZ();
    if (version < 65 && version > 28)
        startupAnimation = p.r_stringZ();
    if (version < 64)
    {
        if (version > 39)
            skeleton.skeletonFlags = p.r_u8();
        if (version > 56)
            skeleton.sourceId = p.r_u16();
    }
}

void ServerHangingLamp::STATE_Read(NetPacket& p, uint16_t size)
{
    if (version > 20)
        ServerDynamicObjectVisual::STATE_Read(p, size);
    if (version >= 69)
        skeleton.Read(p, *this);
    if (version < 32)
        ReadVisual(p);
    if (version < 49)
        return; // the editor's old lamps: not in the games' spawns
    color = p.r_u32();
    brightness = p.r_float();
    colorAnimator = p.r_stringZ();
    range = p.r_float();
    lampFlags = p.r_u16();
    startupAnimation = p.r_stringZ();
    fixedBones = p.r_stringZ();
    health = p.r_float();
    if (version > 55)
    {
        p.r_float(); // virtual size
        p.r_float(); // ambient radius
        p.r_float(); // ambient power
        p.r_stringZ(); // ambient texture
        p.r_stringZ(); // light texture
        p.r_stringZ(); // main bone
        p.r_float();   // spot cone angle
        p.r_stringZ(); // glow texture
        p.r_float();   // glow radius
    }
    if (version > 96)
        p.r_stringZ(); // ambient bone
    if (version > 118)
    {
        p.r_float();
        p.r_float();
        p.r_float();
    }
}

void ServerHelicopter::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    motionName = p.r_stringZ();
    if (version >= 69)
        skeleton.Read(p, *this);
    startupAnimation = p.r_stringZ();
    engineSound = p.r_stringZ();
}

void ServerCar::STATE_Read(NetPacket& p, uint16_t size)
{
    // CSE_ALifeCar::STATE_Read
    ServerDynamicObjectVisual::STATE_Read(p, size);
    if (version > 65)
        skeleton.Read(p, *this);
    if (version > 52 && version < 55)
        p.r_float();
    if (version > 92)
        health = p.r_float();
    if (health > 1.0f)
        health /= 100.0f;
}

void ServerInventoryBox::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    if (version > 124)
    {
        canTake = p.r_u8() == 1;
        closed = p.r_u8() == 1;
        tipText = p.r_stringZ();
    }
}

void ServerObjectBreakable::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    health = p.r_float();
}

void ServerObjectClimable::STATE_Read(NetPacket& p, uint16_t size)
{
    if (version >= 99)
        ServerDynamicObject::STATE_Read(p, size);
    ReadShapes(p);
    if (version > 126)
        material = p.r_stringZ();
}

// ---- items ------------------------------------------------------------------------------------

ServerItem::ServerItem(const char* section) : ServerDynamicObjectVisual(section) {}

void ServerItem::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerDynamicObjectVisual::STATE_Read(p, size);
    // CSE_ALifeInventoryItem::STATE_Read
    if (version > 52)
        condition = p.r_float();
    if (version > 123)
    {
        upgrades.clear();
        for (uint32_t i = 0, n = p.r_u32(); i < n && !p.failed; ++i)
            upgrades.push_back(p.r_stringZ());
    }
}

bool ServerItem::has_upgrade(const char* upgrade) const
{
    return upgrade && std::find(upgrades.begin(), upgrades.end(), upgrade) != upgrades.end();
}

void ServerItem::add_upgrade(const char* upgrade)
{
    if (upgrade && !has_upgrade(upgrade))
        upgrades.emplace_back(upgrade);
}

ServerItemWeapon::ServerItemWeapon(const char* section) : ServerItem(section)
{
    if (const std::string* mag = ConfigLine(sectionName, "ammo_mag_size"))
        magazineSize = static_cast<uint16_t>(std::atoi(mag->c_str()));
}

void ServerItemWeapon::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerItem::STATE_Read(p, size);
    ammoCurrent = p.r_u16();
    ammoElapsed = p.r_u16();
    weaponState = p.r_u8();
    if (version > 40)
        addonFlags = p.r_u8();
    if (version > 46)
        ammoType = p.r_u8();
    if (version > 122)
        grenadesElapsed = p.r_u8();
}

ServerItemAmmo::ServerItemAmmo(const char* section) : ServerItem(section)
{
    if (const std::string* box = ConfigLine(sectionName, "box_size"))
        ammoLeft = static_cast<uint16_t>(std::atoi(box->c_str()));
}

void ServerItemAmmo::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerItem::STATE_Read(p, size);
    ammoLeft = p.r_u16();
}

void ServerItemPda::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerItem::STATE_Read(p, size);
    if (version > 58)
        originalOwner = p.r_u16();
    if (version > 89)
    {
        if (version < 98)
        {
            p.r_s32();
            p.r_s32();
        }
        else
        {
            specificCharacter = p.r_stringZ();
            infoPortion = p.r_stringZ();
        }
    }
}

void ServerItemDocument::STATE_Read(NetPacket& p, uint16_t size)
{
    ServerItem::STATE_Read(p, size);
    if (version < 98)
        p.r_u16();
    else
        document = p.r_stringZ();
}

void ServerItemTorch::STATE_Read(NetPacket& p, uint16_t size)
{
    if (version > 20)
        ServerItem::STATE_Read(p, size);
}
} // namespace noolith::script
