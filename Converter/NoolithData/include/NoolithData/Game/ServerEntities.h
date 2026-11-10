#pragma once

// X-Ray's server entities (OpenXRay xrServerEntities: the CSE_* classes), read from the state data of
// a spawn packet (SpawnObject::state) as their STATE_Read does for the spawn's packet version. Plain
// C++: the simulation and the front end share them. Classes are added as the game logic needs them.

#include "NoolithData/Export.h"

#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
class ByteReader;
}

namespace noolith::game
{
/** CSE_ALifeObject: what every A-Life object has. */
struct AlifeObjectState
{
    std::uint16_t graphId = 0xFFFF;
    float distance = 0.0f;
    std::uint32_t nodeId = 0xFFFFFFFFu; // level vertex
    std::uint32_t flags = 0;
    std::string customData; // the object's own ini text ("[logic]" ...)
    std::uint32_t storyId = 0xFFFFFFFFu;
    std::uint32_t spawnStoryId = 0xFFFFFFFFu;
};

/** CSE_ALifeObject::STATE_Read. Throws (std::runtime_error) on data that ends too early. */
NOOLITH_DATA_API void ReadAlifeObjectState(ByteReader& r, std::uint16_t version, AlifeObjectState& out);

/** One shape of an object's collision form (CSE_Shape: a sphere or a box), in the object's own space (X-Ray, metres). */
struct SpawnShape
{
    enum class Type : std::uint8_t
    {
        Sphere = 0,
        Box = 1
    };
    Type type = Type::Sphere;
    float sphere[4] = {0.0f, 0.0f, 0.0f, 1.0f}; // centre, radius
    float box[12] = {1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0}; // rows i, j, k (the box's full axes) and c (its centre)
};

/** CSE_Shape::cform_read. Throws on short data. */
NOOLITH_DATA_API std::vector<SpawnShape> ReadShapes(ByteReader& r);

/** Which server class an anomaly's section spawns as. */
enum class ZoneEntity
{
    Custom,    // CSE_ALifeCustomZone ("zone")
    Anomalous, // CSE_ALifeAnomalousZone (most anomalies)
    Visual,    // CSE_ALifeZoneVisual (burning fuzz, rusty hair, ameba: a model with animations)
    Torrid     // CSE_ALifeTorridZone (moving along a motion)
};

/** CSE_ALifeCustomZone and the anomaly classes above it. */
struct ZoneSpawnState
{
    AlifeObjectState object;
    std::vector<SpawnShape> shapes;
    std::uint8_t restrictorType = 0; // CSE_ALifeSpaceRestrictor (RestrictionSpace::ERestrictorTypes)
    float maxPower = 0.0f;           // the zone's power unless its section has max_start_power
    std::uint32_t ownerId = 0xFFFFFFFFu;
    std::uint32_t enabledTime = 0;    // s: switched on and off in turn when both are set
    std::uint32_t disabledTime = 0;   // s
    std::uint32_t startTimeShift = 0; // s
    float offlineRadius = 0.0f;       // CSE_ALifeAnomalousZone
    std::uint16_t artefactSpawnCount = 0;
    std::uint32_t artefactPositionOffset = 0;
    std::string visual;           // CSE_ALifeZoneVisual: the model
    std::string startupAnimation; // its idle cycle
    std::string attackAnimation;  // its blowout cycle
    std::string motion;           // CSE_ALifeTorridZone: the object animation it moves along
};

/** The state of a zone of the given server class. False if it doesn't decode. */
NOOLITH_DATA_API bool ReadZoneSpawnState(const std::uint8_t* data, std::size_t size, std::uint16_t version, ZoneEntity entity, ZoneSpawnState& out);
} // namespace noolith::game
