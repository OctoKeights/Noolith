#pragma once

// X-Ray game materials (gamemtl.xr): the physical surface types that level collision triangles,
// models and characters refer to, and the sounds and particles played when two of them meet
// (footsteps, impacts, breaking). Based on OpenXRay xrMaterialSystem/GameMtlLib.cpp (MIT,
// OpenXRay contributors).
//
// Level collision (level.cform) stores each triangle's material id (IndexOfId gives its index,
// as CLevel::Load_GameSpecific_CFORM does); material pairs refer to materials by id too.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
struct GameMaterial
{
    enum : std::uint32_t
    {
        Breakable = 1u << 0,
        Bounceable = 1u << 2,
        Bloodmark = 1u << 4,
        Climbable = 1u << 5,
        Passable = 1u << 7,
        Dynamic = 1u << 8,
        Liquid = 1u << 9,
        SuppressShadows = 1u << 10,
        SuppressWallmarks = 1u << 11,
        ActorObstacle = 1u << 12,
        NoRicochet = 1u << 13,
        Injurious = 1u << 28,
        Shootable = 1u << 29,
        Transparent = 1u << 30,
        SlowDown = 1u << 31,
    };

    std::uint32_t id = 0;
    std::string name;           // "materials\\earth"
    std::uint32_t flags = 0;
    float friction = 1.0f;
    float damping = 1.0f;
    float flotation = 1.0f;     // 1 = no slow-down when walking through it
    float soundOcclusion = 0.0f;
    float shootFactor = 0.0f;        // fShootFactor: the armour piercing a bullet needs to go through (0: shot through freely)
    float bounceDamageFactor = 1.0f;
    float visTransparency = 0.0f;    // how much sight passes through (bushes, grass)
    float injuriousSpeed = 0.0f;     // health lost per second standing in it
    float densityFactor = 0.0f;      // speed a bullet loses per metre inside it (Clear Sky on)
};

struct GameMaterialPair
{
    std::uint32_t mtl0 = 0, mtl1 = 0; // material ids
    std::vector<std::string> stepSounds;     // "material\\actor\\step\\n_earth_1"
    std::vector<std::string> breakingSounds; // X-Ray also uses these for running steps
    std::vector<std::string> collideSounds;
    std::vector<std::string> collideParticles;
    std::vector<std::string> collideMarks;
};

class GameMaterialLibrary
{
public:
    // Parses gamemtl.xr. Throws std::runtime_error on malformed data.
    NOOLITH_DATA_API void Load(const Bytes& data);

    const std::vector<GameMaterial>& Materials() const { return m_materials; }
    const std::vector<GameMaterialPair>& Pairs() const { return m_pairs; }

    // Index (file order) of the material with this name (case-insensitive), or -1.
    NOOLITH_DATA_API int IndexOf(const std::string& name) const;
    // Index of the material with this id, or -1.
    NOOLITH_DATA_API int IndexOfId(std::uint32_t id) const;

    // The pair for two materials given by index, or nullptr.
    NOOLITH_DATA_API const GameMaterialPair* Pair(int index0, int index1) const;

private:
    std::vector<GameMaterial> m_materials;
    std::vector<GameMaterialPair> m_pairs;
    std::vector<int> m_pairTable; // index0 * count + index1 -> pair index
};
} // namespace noolith
