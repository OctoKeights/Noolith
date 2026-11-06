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

// The physics of one bone of a skeleton (OGF_S_IKDATA: X-Ray's SBoneShape, SJointIKData, mass), in
// Unreal space and units (cm), in the bone's own frame as the .nmesh bind pose gives it.
struct BonePhysics
{
    std::string name, parent;     // lower case
    std::string material;         // game material ("objects\\metal_box")
    std::uint16_t shapeType = 0;  // SBoneShape::EShapeType: 0 none, 1 box, 2 sphere, 3 cylinder
    std::uint16_t shapeFlags = 0; // 1 no pickable, 2 remove after break, 4 no physics, 8 no fog collider
    float boxRotation[4] = {0, 0, 0, 1}; // quaternion (x, y, z, w)
    float boxCenter[3] = {}, boxHalf[3] = {};
    float sphereCenter[3] = {}, sphereRadius = 0;
    float cylinderCenter[3] = {}, cylinderDirection[3] = {}, cylinderHeight = 0, cylinderRadius = 0;
    std::uint32_t jointType = 0;  // EJointType: 0 rigid, 1 cloth, 2 joint, 3 wheel, 4 none, 5 slider
    // Per X-Ray bone axis (X, Y, Z): the limits as the editor stores them (radians; a slider's
    // first one in metres), then the spring and damping factors.
    float limits[3][4] = {};
    float spring = 1, damping = 1;
    std::uint32_t ikFlags = 0;    // 1: breakable
    float breakForce = 0, breakTorque = 0, friction = 0;
    float mass = 0;
    float centerOfMass[3] = {};
};

// The bones' physics of a skeleton OGF, in OGF bone order; empty for a model without a skeleton.
// Throws std::runtime_error on a broken file.
std::vector<BonePhysics> ReadOgfPhysics(const Bytes& file);
} // namespace noolith
