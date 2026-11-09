#pragma once

// all.spawn: X-Ray's game-wide spawn file, written by xrAI from the levels' level.spawn files and
// read by the A-Life simulator when a game starts (OpenXRay xrGame/alife_spawn_registry.cpp). Its
// chunks: 0 the header; 1 the spawn graph, one vertex per object with the object's spawn packet
// (CSE_Abstract::Spawn_Write, the M_SPAWN message) and its update packet (M_UPDATE), as
// CServerEntityWrapper saves them; 2 the artefact spawn points; 3 the patrol paths of every level
// (CPatrolPathStorage); 4, in Call of Pripyat, the game graph (NoolithData/AiGraph.h reads it).
//
// The packets are kept as they are, for the server entities' Spawn_Read (the script engine's
// ServerEntities.h): the state inside them differs per class and spawn version. Positions are
// X-Ray's (metres: x right, y up, z forward), unlike LevelSpawn.h's, which the level builder uses.

#include "NoolithData/Compression.h"
#include "NoolithData/Export.h"

#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
/** One object of the spawn graph: its packets without their length prefixes (the spawn packet starts with M_SPAWN, the update packet with M_UPDATE). */
struct SpawnVertex
{
    std::uint32_t vertexId = 0;
    Bytes spawnPacket;
    Bytes updatePacket;
};

/** CPatrolPoint: a way point of a patrol path. */
struct PatrolPoint
{
    std::string name;          // "wp00", "name|a=idle"
    float position[3] = {};    // X-Ray metres
    std::uint32_t flags = 0;   // the editor's 32 flags (patrol:flag(index, bit))
    std::uint32_t levelVertexId = 0xFFFFFFFFu;
    std::uint16_t gameVertexId = 0xFFFF;
};

/** A link of a patrol path (its graph's edge). */
struct PatrolLink
{
    std::uint32_t from = 0, to = 0;
    float probability = 1.0f;
};

/** CPatrolPath: a named path of points with the links between them. */
struct PatrolPath
{
    std::string name;
    std::vector<PatrolPoint> points;
    std::vector<PatrolLink> links;

    /** The index of a point by its name, or -1. */
    NOOLITH_DATA_API int Index(const std::string& pointName) const;
    /** No link leaves the point (CPatrolPath::terminal). */
    NOOLITH_DATA_API bool Terminal(std::uint32_t point) const;
    /** The point nearest a position, or -1 when the path is empty. */
    NOOLITH_DATA_API int Nearest(const float position[3]) const;
};

struct AllSpawn
{
    std::uint32_t version = 0;     // the header's (10 in Call of Pripyat)
    std::uint32_t objectCount = 0; // the header's count (the vertices normally match)
    std::uint32_t levelCount = 0;
    std::vector<SpawnVertex> vertices; // in the file's order (the order the simulator spawns them)
    std::vector<PatrolPath> patrols;

    /** A patrol path by name (exact, as X-Ray looks them up), or nullptr. */
    NOOLITH_DATA_API const PatrolPath* Patrol(const std::string& name) const;

    std::map<std::string, std::uint32_t> patrolIndex; // name -> index in patrols
};

/** Parses all.spawn. False with the reason if it isn't one (a missing header or spawn graph). */
NOOLITH_DATA_API bool ReadAllSpawn(const Bytes& data, AllSpawn& out, std::string* error = nullptr);
/** Reads and parses the file (UTF-8 path). */
NOOLITH_DATA_API bool ReadAllSpawnFile(const std::string& path, AllSpawn& out, std::string* error = nullptr);
} // namespace noolith
