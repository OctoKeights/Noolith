#pragma once

// A level's spawn data (levels\<name>\level.spawn) and static particles (level.ps_static).
//
// level.spawn holds one server-entity packet per chunk (CSE_Abstract::Spawn_Write in OpenXRay
// xrServerEntities/xrServer_Object_Base.cpp, MIT): section, name, position, angles and then the
// entity's own state. Only the common header is decoded here; the state differs per entity class
// and game version, so instead of decoding it its strings are collected (an entity's model is one
// of them, e.g. "dynamics\\box\\box_1a") and the caller picks the one that names a converted model.
//
// Positions and transforms are in Unreal space (cm), like the rest of the converted data.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
struct SpawnObject
{
    std::string section;        // "physic_object", "actor", "medkit", ...
    std::string name;           // "zat_physic_object_0015"
    float position[3] = {};     // Unreal space, cm
    float angles[3] = {};       // X-Ray o_Angle (radians: pitch, yaw, roll)
    std::array<float, 12> transform{}; // rows X, Y, Z axes, translation (like level.json tree instances)
    std::uint16_t version = 0;  // spawn packet version
    std::uint16_t id = 0xFFFF;
    std::uint16_t parent = 0xFFFF; // set for items inside an inventory (not placed in the world)
    std::vector<std::string> strings; // zero-terminated strings in the entity state, in order
    std::vector<std::uint8_t> state;  // the entity's own data (CSE_Abstract::STATE_Read), for its class to read
};

// Parses level.spawn. Packets that don't decode are skipped.
NOOLITH_DATA_API std::vector<SpawnObject> ReadLevelSpawn(const Bytes& data);

struct StaticParticle
{
    std::string effect;         // "zones\\zone_thermal_idle"
    std::array<float, 12> transform{}; // rows X, Y, Z axes, translation (Unreal space)
};

NOOLITH_DATA_API std::vector<StaticParticle> ReadStaticParticles(const Bytes& data);

// X-Ray row-major 4x4 matrix (rows i, j, k, c) -> the 12-float Unreal transform above.
NOOLITH_DATA_API std::array<float, 12> XrayMatrixToUnreal(const float m[16]);

// X-Ray Fmatrix::setXYZ(angles) with translation (X-Ray metres) -> 12-float Unreal transform.
NOOLITH_DATA_API std::array<float, 12> XrayAnglesToUnreal(const float angles[3], const float position[3]);
} // namespace noolith
