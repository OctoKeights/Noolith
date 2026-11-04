#pragma once

// X-Ray OGF models (meshes\*.ogf): static, hierarchical, progressive and skinned.
// Based on OpenXRay xrCore/FMesh.hpp, Layers/xrRender/FVisual.cpp, FProgressive.cpp,
// FHierrarhyVisual.cpp, SkeletonX.cpp and SkeletonCustom.cpp (MIT, OpenXRay contributors).

#include "NoolithData/Mesh.h"

#include <array>
#include <cstdint>
#include <string>

namespace noolith
{
class ByteReader;

// Model types (OGF header "type").
enum class OgfType : std::uint8_t
{
    Normal = 0,
    Hierarchy = 1,
    Progressive = 2,
    SkeletonAnim = 3,
    SkeletonGeomPm = 4,
    SkeletonGeomSt = 5,
    Lod = 6,
    TreeSt = 7,
    ParticleEffect = 8,
    ParticleGroup = 9,
    SkeletonRigid = 10,
    TreePm = 11,
};

struct OgfModelInfo
{
    OgfType type = OgfType::Normal;
    std::size_t parts = 0;        // geometry leaves merged into the mesh
    bool skeleton = false;
    std::string motionRefs;       // OGF_S_MOTION_REFS(2): animation files this model uses
    std::string userData;         // OGF_S_USERDATA ini text
};

// Reads a standalone OGF file into a single mesh. Every geometry part becomes a section with its
// own material; the highest level of detail is used. Skinned models keep their bones and weights
// (vertices are in bind pose). Throws std::runtime_error.
Mesh ReadOgf(const Bytes& file, OgfModelInfo* info = nullptr);

// Material for an X-Ray shader + texture pair (texture: X-Ray name, e.g. "wood\wood_board1").
MeshMaterial MakeMaterial(const std::string& shader, const std::string& textureList);

// Converts an X-Ray 3x3 rotation (rows i, j, k) into an Unreal-space quaternion (x, y, z, w).
std::array<float, 4> XrayRotationToUnrealQuat(const float rows[3][3]);
} // namespace noolith
