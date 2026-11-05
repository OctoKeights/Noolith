#pragma once

// The records the graphics card particle simulation (Shaders/NoolithParticles.usf) works on, built
// from the particle library: effect definitions and their actions (uploaded once), and per player
// (an effect or a group played somewhere) its emitters, group items and pools of child effects. The
// layouts here and in the shader must match (the constants are repeated there).
//
// Used by Source/NoolithGpu (the Unreal side) and by the tests, which run the shader's code on the
// CPU and compare it with Particles.h.

#include "NoolithData/Export.h"
#include "NoolithData/Particles.h"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith::gpu
{
constexpr std::uint32_t MaxActions = 16;
constexpr std::uint32_t ActionVecs = 31;
constexpr std::uint32_t DefDwords = 32;
constexpr std::uint32_t EmitterDwords = 32;
constexpr std::uint32_t PlayerDwords = 16;
constexpr std::uint32_t ItemDwords = 16;
constexpr std::uint32_t PoolDwords = 8;
constexpr std::uint32_t ParticleVecs = 5;
constexpr std::uint32_t RenderTexels = 6;
constexpr std::uint32_t RenderWidth = 4096;
constexpr std::uint32_t MaxParticlesPerEffect = 16384;
constexpr std::uint32_t None = 0xFFFFFFFFu;

// Emitter fields and flags
enum : std::uint32_t
{
    E_DEF = 0, E_FLAGS, E_COUNT, E_MEMDT, E_ELAPSED, E_SEED, E_STEP, E_SLOT, E_ACTIONSTATE, E_FRAMEMS, E_PLAYER, E_ITEM,
    E_M = 12, E_VEL = 28, E_REGION = 31,
};
enum : std::uint32_t
{
    EF_PLAYING = 1, EF_DEFERRED = 2, EF_INUSE = 4, EF_RELATED = 8, EF_REWIND = 16, EF_CLEARED = 32, EF_DIRTY = 64, EF_CHILD = 128,
};
enum : std::uint32_t
{
    P_KIND = 0, P_FLAGS, P_FIRSTITEM, P_ITEMCOUNT, P_TIME, P_TIMELIMIT, P_EMITTER, P_REGION,
};
enum : std::uint32_t
{
    PF_PLAYING = 1, PF_DEFERRED = 2,
};
enum : std::uint32_t
{
    I_EMITTER = 0, I_FLAGS, I_TIME0, I_TIME1, I_POOLPLAY, I_POOLBIRTH, I_POOLDEAD, I_PLAYER,
};
enum : std::uint32_t
{
    PO_FIRST = 0, PO_COUNT, PO_DEF, PO_KIND, PO_ITEM,
};
// Player commands (bits)
enum : std::uint32_t
{
    CMD_UPDATE_PARENT = 1, CMD_STOP = 2, CMD_STOP_DEFERRED = 4, CMD_PLAY = 8, CMD_ON_FRAME = 16,
};
// Write targets (WriteCS)
enum : std::uint32_t
{
    W_EMITTERS = 0, W_ACTIONSTATES, W_PLAYERS, W_ITEMS, W_POOLS,
};

struct ParticleTables
{
    std::vector<std::uint32_t> defs;                    // DefDwords per effect (ParticleLibrary::EffectAt order)
    std::vector<std::array<std::uint32_t, 4>> actions;  // ActionVecs per action
    std::vector<std::int32_t> noisePerm;                // 514
    std::vector<std::array<float, 4>> noiseGrad;        // 514
};
NOOLITH_DATA_API ParticleTables BuildParticleTables(const ParticleLibrary& library);

// First-fit ranges of a growable array (emitters, particle slots, ...).
class RangeAllocator
{
public:
    NOOLITH_DATA_API std::uint32_t Allocate(std::uint32_t count);
    NOOLITH_DATA_API void Free(std::uint32_t first, std::uint32_t count);
    std::uint32_t Size() const { return m_size; } // high-water mark

private:
    std::vector<std::pair<std::uint32_t, std::uint32_t>> m_free; // sorted (first, count)
    std::uint32_t m_size = 0;
};

struct ParticleAllocators
{
    RangeAllocator players, emitters, actionStates, items, pools, slots;
};

struct ParticleWrite
{
    std::uint32_t buffer, dword, value;
};

// Something to draw: a run of particle slots with one effect's sprites (an item's effect, or a
// pool of its child effects, all the same effect).
struct ParticleDrawBatch
{
    std::uint32_t def = 0;       // effect definition
    std::uint32_t slotFirst = 0;
    std::uint32_t slots = 0;
    std::uint32_t item = 0;      // group item (0 for an effect)
    std::uint32_t kind = 0;      // 0 the item's effect, 1 on-play children, 2 on-birth, 3 on-death
};

struct ParticlePlayerLayout
{
    std::uint32_t player = None;
    std::uint32_t emitterFirst = 0, emitterCount = 0;   // all of the player's emitters (consecutive)
    std::uint32_t mainEmitters = 0;                     // the first ones: the items' (or the effect's)
    std::uint32_t actionStateFirst = 0, actionStateCount = 0;
    std::uint32_t itemFirst = 0, itemCount = 0;
    std::uint32_t poolFirst = 0, poolCount = 0;
    std::uint32_t slotFirst = 0, slotCount = 0;
    bool collides = false; // some of its effects collide with the level
    std::vector<ParticleDrawBatch> batches;
};

// Child pools: how many children an item can have going at once.
NOOLITH_DATA_API std::uint32_t ParticlePoolSize(std::uint32_t parentMax, std::uint32_t childMax);

// Allocates a player for an effect or group (by name) and the writes that set up its records.
// Returns false if there's no such effect or group.
NOOLITH_DATA_API bool BuildParticlePlayer(const ParticleLibrary& library, const std::string& name, std::uint32_t seed,
    ParticleAllocators& alloc, ParticlePlayerLayout& out, std::vector<ParticleWrite>& writes);
NOOLITH_DATA_API void FreeParticlePlayer(ParticleAllocators& alloc, const ParticlePlayerLayout& layout);

// A command for PlayerCS: 6 x uint4 (player, ops, ms, 0), matrix rows i j k c, velocity.
NOOLITH_DATA_API void PackParticleCommand(std::uint32_t player, std::uint32_t ops, std::uint32_t ms, const float m[16],
    const PVec& velocity, std::vector<std::array<std::uint32_t, 4>>& out);

// The level's static triangles around a player, for effects that collide (RayPick).
struct ParticleCollisionRegion
{
    float minX = 0, minZ = 0, cellSize = 2;
    std::uint32_t dimX = 0, dimZ = 0;
    std::vector<std::array<float, 9>> triangles; // X-Ray metres, the level's winding
};
struct ParticleCollisionTables
{
    std::vector<std::uint32_t> regions;               // 8 per region
    std::vector<std::array<std::uint32_t, 2>> cells;  // first, count
    std::vector<std::uint32_t> cellTris;
    std::vector<std::array<float, 4>> tris;           // 3 per triangle
};
NOOLITH_DATA_API void AppendCollisionRegion(const ParticleCollisionRegion& region, ParticleCollisionTables& out);
// The shader's RayPick on the CPU (for the CPU simulation): every triangle of the region.
NOOLITH_DATA_API bool RegionRayPick(const ParticleCollisionRegion& region, const PVec& start, const PVec& dir, float range,
    float& hitRange, PVec& normal);
} // namespace noolith::gpu
