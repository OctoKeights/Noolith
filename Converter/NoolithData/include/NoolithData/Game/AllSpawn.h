#pragma once

// The game's spawn (spawns\all.spawn: OpenXRay xrGame/alife_spawn_registry.cpp and
// server_entity_wrapper.cpp): every object the A-Life simulator starts a new game with, as the
// server entities' spawn and update packets, grouped in a spawn graph (a group spawns one of its
// children); the patrol paths; Call of Pripyat's game graph. Plain C++: the simulator makes its
// server objects from these packets as X-Ray does (CSE_Abstract::Spawn_Read, then STATE_Read and
// UPDATE_Read of the object's class).

#include "NoolithData/Chunks.h"
#include "NoolithData/Export.h"

#include <cstddef>
#include <cstdint>
#include <map>
#include <string>
#include <utility>
#include <vector>

namespace noolith::game
{
/** CSE_Abstract::Spawn_Read: a server entity's spawn packet, up to its own state (positions in X-Ray space). */
struct SpawnEntity
{
    std::string section; // s_name
    std::string name;    // s_name_replace
    std::uint8_t gameId = 0;
    std::uint8_t rp = 0xFE;
    float position[3] = {};
    float angles[3] = {};
    std::uint16_t respawnTime = 0;
    std::uint16_t id = 0xFFFF;
    std::uint16_t parent = 0xFFFF;
    std::uint16_t phantom = 0xFFFF;
    std::uint16_t flags = 0;
    std::uint16_t version = 0;
    std::uint16_t gameType = 0;
    std::uint16_t scriptVersion = 0;
    std::uint16_t spawnId = 0xFFFF;
    std::vector<std::uint8_t> clientData;
    std::vector<std::uint8_t> state;  // what its class's STATE_Read reads
    std::vector<std::uint8_t> update; // what its class's UPDATE_Read reads (after the M_UPDATE header)
};

/** A spawn packet (beginning with M_SPAWN). False if it doesn't decode. */
NOOLITH_DATA_API bool ReadSpawnEntity(const std::uint8_t* data, std::size_t size, SpawnEntity& out);

/** CPatrolPoint and CPatrolPath (X-Ray space). */
struct PatrolPoint
{
    std::string name;
    float position[3] = {};
    std::uint32_t flags = 0;
    std::uint32_t levelVertex = 0xFFFFFFFFu;
    std::uint16_t gameVertex = 0xFFFF;
};

struct PatrolPath
{
    struct Link
    {
        std::uint32_t from = 0, to = 0;
        float weight = 1.0f;
    };
    std::string name;
    std::vector<PatrolPoint> points;
    std::vector<Link> links;
};

class AllSpawn
{
public:
    struct Header
    {
        std::uint32_t version = 0;
        std::uint8_t guid[16] = {};
        std::uint8_t graphGuid[16] = {};
        std::uint32_t spawnCount = 0;
        std::uint32_t levelCount = 0;
    };
    /** A vertex of the spawn graph: an object to spawn, or a group of them. */
    struct Spawn
    {
        std::uint16_t id = 0xFFFF; // _SPAWN_ID
        SpawnEntity entity;
        std::vector<std::pair<std::uint16_t, float>> children; // spawn id, weight
    };

    /** Parses all.spawn; false if it doesn't decode. */
    NOOLITH_DATA_API bool Read(const Bytes& data);

    const Header& GetHeader() const { return header; }
    const std::vector<Spawn>& Spawns() const { return spawns; }
    NOOLITH_DATA_API const Spawn* Find(std::uint16_t id) const;
    /** CALifeSpawnRegistry::build_root_spawns: the vertices nothing leads to. */
    NOOLITH_DATA_API std::vector<std::uint16_t> Roots() const;
    /**
     * CALifeSpawnRegistry::fill_new_spawns for a new game: the spawns that come in (a group gives
     * one of its children, picked by weight with random(weight sum)). random(n) returns 0..n.
     */
    template <typename Random>
    std::vector<std::uint16_t> NewGameSpawns(Random&& random) const
    {
        std::vector<std::uint16_t> out;
        for (std::uint16_t root : Roots())
            Fill(root, out, random);
        return out;
    }

    const std::map<std::string, PatrolPath>& Patrols() const { return patrols; }
    /** Call of Pripyat's game graph (chunk 4); empty for the games that keep it in game.graph. */
    const Bytes& GameGraph() const { return gameGraph; }
    /** The artefact spawn positions (chunk 2), as they are. */
    const Bytes& ArtefactSpawns() const { return artefactSpawns; }

private:
    template <typename Random>
    void Fill(std::uint16_t id, std::vector<std::uint16_t>& out, Random& random) const
    {
        const Spawn* s = Find(id);
        if (!s)
            return;
        if (s->children.empty())
        {
            out.push_back(s->id);
            return;
        }
        // flSpawnSingleItemOnly (set for every spawn): one child, by weight.
        float sum = 0.0f;
        for (const auto& c : s->children)
            sum += c.second;
        const float pick = random(sum);
        float accumulator = 0.0f;
        for (const auto& c : s->children)
        {
            accumulator += c.second;
            if (accumulator > pick)
            {
                Fill(c.first, out, random);
                return;
            }
        }
    }

    Header header;
    std::vector<Spawn> spawns;
    std::map<std::uint16_t, std::size_t> byId;
    std::map<std::string, PatrolPath> patrols;
    Bytes gameGraph;
    Bytes artefactSpawns;
};
} // namespace noolith::game
