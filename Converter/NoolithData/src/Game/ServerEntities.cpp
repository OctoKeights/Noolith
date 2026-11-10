#include "NoolithData/Game/ServerEntities.h"

#include "NoolithData/Chunks.h"

#include <stdexcept>

namespace noolith::game
{
void ReadAlifeObjectState(ByteReader& r, std::uint16_t version, AlifeObjectState& out)
{
    // CSE_ALifeObject::STATE_Read (xrServer_Objects_ALife.cpp)
    if (version >= 1)
    {
        if (version > 24)
        {
            if (version < 83)
                r.F32(); // spawn probability
        }
        else
            r.U8();
        if (version < 83)
            r.U32();
        if (version < 4)
            r.U16();
        out.graphId = r.U16();
        out.distance = r.F32();
    }
    if (version >= 4)
        r.U32(); // direct control
    if (version >= 8)
        out.nodeId = r.U32();
    if (version > 22 && version <= 79)
        r.U16(); // spawn id
    if (version > 23 && version < 84)
        r.StringZ(); // spawn control
    if (version > 49)
        out.flags = r.U32();
    if (version > 57)
        out.customData = r.StringZ();
    if (version > 61)
        out.storyId = r.U32();
    if (version > 111)
        out.spawnStoryId = r.U32();
}

std::vector<SpawnShape> ReadShapes(ByteReader& r)
{
    std::vector<SpawnShape> shapes;
    for (std::uint8_t count = r.U8(); count; --count)
    {
        SpawnShape s;
        const std::uint8_t type = r.U8();
        if (type == 0)
        {
            s.type = SpawnShape::Type::Sphere;
            r.Read(s.sphere, sizeof(s.sphere));
        }
        else if (type == 1)
        {
            s.type = SpawnShape::Type::Box;
            r.Read(s.box, sizeof(s.box)); // r_matrix: i, j, k, c
        }
        else
            throw std::runtime_error("unknown shape type");
        shapes.push_back(s);
    }
    return shapes;
}

bool ReadZoneSpawnState(const std::uint8_t* data, std::size_t size, std::uint16_t version, ZoneEntity entity, ZoneSpawnState& out)
{
    try
    {
        ByteReader r(data, size);
        // CSE_ALifeSpaceRestrictor: the object, its shapes and its restrictor type.
        ReadAlifeObjectState(r, version, out.object);
        out.shapes = ReadShapes(r);
        if (version > 74)
            out.restrictorType = r.U8();

        // CSE_ALifeCustomZone
        out.maxPower = r.F32();
        if (version < 113)
        {
            r.F32();
            r.U32();
        }
        if (version > 66 && version < 118)
            r.U32();
        if (version > 102)
            out.ownerId = r.U32();
        if (version > 105)
        {
            out.enabledTime = r.U32();
            out.disabledTime = r.U32();
        }
        if (version > 106)
            out.startTimeShift = r.U32();

        if (entity == ZoneEntity::Torrid)
        {
            out.motion = r.StringZ(); // CSE_Motion::motion_read
            return true;
        }
        if (entity == ZoneEntity::Custom)
            return true;

        // CSE_ALifeAnomalousZone
        if (version > 21)
        {
            out.offlineRadius = r.F32();
            if (version < 113)
            {
                r.F32();
                for (std::uint16_t i = 0, n = r.U16(); i < n; ++i)
                {
                    r.StringZ();
                    if (version > 26)
                        r.F32();
                    else
                        r.U32();
                }
            }
        }
        if (version > 25)
        {
            out.artefactSpawnCount = r.U16();
            out.artefactPositionOffset = r.U32();
        }
        if (version < 67 && version > 27)
            r.U32();
        if (version > 38 && version < 113)
            r.F32();
        if (version > 78 && version < 113)
        {
            r.F32();
            r.F32();
            r.F32();
        }
        if (version == 102)
            r.U32();

        if (entity == ZoneEntity::Visual)
        {
            // CSE_Visual::visual_read, then the animations
            out.visual = r.StringZ();
            if (version > 103)
                r.U8(); // flags
            out.startupAnimation = r.StringZ();
            out.attackAnimation = r.StringZ();
        }
        return true;
    }
    catch (const std::exception&)
    {
        return false;
    }
}
} // namespace noolith::game
