#pragma once

// Detail objects (grass, flowers, small stones): levels\<name>\level.details. Based on OpenXRay
// Layers/xrRender/DetailFormat.h, DetailModel.cpp and DetailManager_Decompress.cpp (MIT,
// OpenXRay contributors).
//
// The file holds a few small meshes (the "objects") and a grid of 2 x 2 m slots. Each slot names
// up to four objects with a 2 x 2 density map each; the game scatters instances in a slot when the
// camera gets near (cache_Decompress): a jittered grid, dithered against the density, each
// instance dropped onto the ground with a random yaw and scale. GenerateSlot does the same, with
// the same random sequences, so the grass lands where it does in the original.
//
// Everything here is in Unreal space (cm, X forward, Y right, Z up).

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <array>
#include <cstdint>
#include <functional>
#include <string>
#include <vector>

namespace noolith
{
struct DetailObject
{
    std::string shader;   // "details\\blend"
    std::string texture;  // "build_details" (looked up as levels/<name>/<texture> first, then textures/<texture>)
    std::uint32_t flags = 0; // 1 = doesn't sway in the wind
    float minScale = 1.0f, maxScale = 1.0f;
    std::vector<std::array<float, 5>> vertices; // x, y, z (Unreal cm), u, v
    std::vector<std::uint16_t> indices;
};

struct DetailInstance
{
    std::uint8_t object = 0; // index into DetailData::objects
    float position[3] = {};  // on the ground, Unreal cm
    float yaw = 0;           // radians about Unreal Z
    float scale = 1;
    float sun = 1, hemi = 1; // baked light in the slot (0..1)
};

class DetailData
{
public:
    // Parses level.details (version 3). Throws std::runtime_error on bad data.
    NOOLITH_DATA_API void Load(const Bytes& data);

    const std::vector<DetailObject>& Objects() const { return m_objects; }

    // Slot grid. Slot (sx, sy) covers Unreal X [sx*200, sx*200+200) cm and Y [sy*200, ...).
    NOOLITH_DATA_API bool SlotRange(int& minX, int& minY, int& maxX, int& maxY) const;
    NOOLITH_DATA_API bool SlotEmpty(int sx, int sy) const;
    // Height range of a slot (cm).
    NOOLITH_DATA_API void SlotHeight(int sx, int sy, float& bottom, float& top) const;

    // Ground height under (x, y) between top and bottom (cm); return false if there is none
    // (or the ground there shouldn't get grass, e.g. a passable material).
    using GroundFn = std::function<bool(float x, float y, float top, float bottom, float& groundZ)>;

    // Instances of one slot, as the game would place them. density: spacing in metres (the game's
    // r__detail_density, 0.3 by default; larger = fewer); heightScale: r__detail_height (1).
    NOOLITH_DATA_API void GenerateSlot(int sx, int sy, float density, float heightScale, const GroundFn& ground,
        std::vector<DetailInstance>& out) const;

    // A slot's raw data, for placing its instances elsewhere (on the graphics card) the same way
    // GenerateSlot does. xrX/xrZ: the X-Ray slot coordinates (our sy, sx).
    struct SlotData
    {
        int xrX = 0, xrZ = 0;
        float yBase = 0, yHeight = 0; // X-Ray metres
        std::uint8_t id[4] = {0x3F, 0x3F, 0x3F, 0x3F}; // object per part, 0x3F = empty
        float alpha[4][4] = {};       // per part: four corner densities, 0..255
        float sun = 1, hemi = 1;
    };
    NOOLITH_DATA_API bool GetSlot(int sx, int sy, SlotData& out) const;
    // The 16 x 16 dither matrix GenerateSlot compares densities against ([column][row]).
    const int* DitherMatrix() const { return &m_dither[0][0]; }

    // An object as an .nmesh (two-sided masked material with its texture), for the Unreal loader.
    NOOLITH_DATA_API Bytes ObjectNmesh(std::size_t object, const std::string& textureKey) const;

private:
    struct Slot
    {
        float yBase, yHeight;    // X-Ray metres
        std::uint8_t id[4];
        float sun, hemi;
        float alpha[4][4];       // per part: four corner densities, 0..255
    };
    const Slot* At(int sx, int sy) const;

    std::vector<DetailObject> m_objects;
    std::vector<Slot> m_slots;
    int m_offsX = 0, m_offsZ = 0;
    std::uint32_t m_sizeX = 0, m_sizeZ = 0;
    int m_dither[16][16] = {};
};
} // namespace noolith
