#pragma once

// Meshes in Noolith's own representation, and the .nmesh file the Unreal loader reads.
//
// All geometry here is already in Unreal space: centimetres, X forward, Y right, Z up
// (left-handed, like X-Ray, so triangle winding is unchanged). Use ToUnreal() on X-Ray data.
//
// .nmesh layout (little-endian). The Unreal loader (Source/Noolith/NoolithMeshLoader.cpp) reads
// the same layout; keep the two in sync and bump kNmeshVersion on any change.
//
//   NmeshHeader                                64 bytes
//   NmeshVertex[vertexCount]                   60 bytes each
//   NmeshSkin[vertexCount]                     12 bytes each, only if NmeshFlagSkinned
//   u32 indices[indexCount]                    triangle list in X-Ray (Direct3D) winding; the Unreal loader reverses it
//   NmeshSection[sectionCount]                 12 bytes each
//   materials[materialCount]                   str shader, str textures, u32 blend, u32 flags
//   bones[boneCount]                           str name, i32 parent, f32 pos[3], f32 rot[4] (x,y,z,w)
//   strings: u16 byte length + UTF-8 bytes

#include "NoolithData/Compression.h"
#include "NoolithData/Export.h"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
constexpr std::uint32_t kNmeshMagic = 0x48534D4E; // "NMSH"
constexpr std::uint32_t kNmeshVersion = 1;

enum NmeshFlags : std::uint32_t
{
    NmeshFlagSkinned = 1u << 0,
    NmeshFlagLightmapUv = 1u << 1, // uv1 holds lightmap coordinates
    NmeshFlagVertexColor = 1u << 2,
    NmeshFlagCollisionOnly = 1u << 3,
};

struct Vec3
{
    float x = 0, y = 0, z = 0;
};

// X-Ray (metres, X right, Y up, Z forward) -> Unreal (centimetres, X forward, Y right, Z up).
inline Vec3 ToUnreal(float x, float y, float z, float scale = 100.0f) { return {z * scale, x * scale, y * scale}; }
inline Vec3 ToUnrealDir(float x, float y, float z) { return {z, x, y}; }

#pragma pack(push, 1)
struct NmeshHeader
{
    std::uint32_t magic = kNmeshMagic;
    std::uint32_t version = kNmeshVersion;
    std::uint32_t flags = 0;
    std::uint32_t vertexCount = 0;
    std::uint32_t indexCount = 0;
    std::uint32_t sectionCount = 0;
    std::uint32_t materialCount = 0;
    std::uint32_t boneCount = 0;
    float boundsMin[3] = {};
    float boundsMax[3] = {};
    std::uint32_t reserved[2] = {};
};

struct NmeshVertex
{
    float position[3];
    float normal[3];
    float tangent[4];  // xyz + binormal sign in w
    float uv0[2];
    float uv1[2];      // lightmap UV for level geometry, else copy of uv0
    std::uint8_t color[4]; // RGBA; level geometry: RGB light, A sun/hemi
};

struct NmeshSkin
{
    std::uint16_t bones[4];
    std::uint8_t weights[4]; // sum 255
};

struct NmeshSection
{
    std::uint32_t firstIndex;
    std::uint32_t indexCount;
    std::uint32_t materialIndex;
};
#pragma pack(pop)

static_assert(sizeof(NmeshHeader) == 64, "NmeshHeader layout");
static_assert(sizeof(NmeshVertex) == 60, "NmeshVertex layout");
static_assert(sizeof(NmeshSkin) == 12, "NmeshSkin layout");
static_assert(sizeof(NmeshSection) == 12, "NmeshSection layout");

// The blend modes the Unreal side has base materials for (it treats every value above 2 as 2 and
// keeps only Opaque/Masked meshes in Nanite). Additive and multiplying shaders are Translucent,
// with MaterialAdditive / MaterialModulate saying how X-Ray really blends them.
enum class BlendMode : std::uint32_t
{
    Opaque = 0,
    Masked = 1,      // alpha test
    Translucent = 2, // alpha blend (glass, water), and the additive / multiplying shaders
};

enum MaterialFlags : std::uint32_t
{
    MaterialTwoSided = 1u << 0,
    MaterialAdditive = 1u << 1, // X-Ray adds it to the frame (D3DBLEND_ONE / SRCALPHA, ONE): glows, light shafts
    MaterialModulate = 1u << 2, // X-Ray multiplies the frame by it (D3DBLEND_DESTCOLOR, ...): wallmarks, shadows
};

// How an X-Ray shader blends: a blend mode plus MaterialAdditive / MaterialModulate.
struct ShaderBlend
{
    BlendMode blend = BlendMode::Opaque;
    std::uint32_t flags = 0;
};

struct MeshMaterial
{
    std::string shader;    // X-Ray shader, e.g. "models\model" or "def_shaders\def_aref"
    std::string textures;  // texture keys, comma-separated, e.g. "textures/wood/wood_board1,levels/zaton/lmap#1_1"
    BlendMode blend = BlendMode::Opaque;
    std::uint32_t flags = 0;
};

struct MeshBone
{
    std::string name;
    std::int32_t parent = -1;
    float position[3] = {};            // parent-local, Unreal space
    float rotation[4] = {0, 0, 0, 1};  // parent-local quaternion (x, y, z, w), Unreal space
};

struct Mesh
{
    std::vector<NmeshVertex> vertices;
    std::vector<NmeshSkin> skin;        // empty, or one per vertex
    std::vector<std::uint32_t> indices;
    std::vector<NmeshSection> sections;
    std::vector<MeshMaterial> materials;
    std::vector<MeshBone> bones;
    std::uint32_t flags = 0;

    // Index of an existing identical material, or a new one.
    std::uint32_t AddMaterial(const MeshMaterial& material);

    // Appends geometry from another mesh, merging materials.
    void Append(const Mesh& other);

    // Merges sections that share a material (after Append) so each material is drawn once.
    void MergeSections();

    std::size_t TriangleCount() const { return indices.size() / 3; }
};

// Computes per-vertex tangents from positions, normals and uv0 (for data without tangents).
NOOLITH_DATA_API void ComputeTangents(Mesh& mesh);

// Bounding box of all vertices.
NOOLITH_DATA_API void ComputeBounds(const Mesh& mesh, float outMin[3], float outMax[3]);

NOOLITH_DATA_API Bytes WriteNmesh(const Mesh& mesh);

// Binary glTF 2.0 (.glb) for inspection in Blender or an image viewer. Geometry, uv0 and
// one material per texture name; no textures embedded, no skinning. Converts Unreal space back
// to glTF conventions (metres, Y up, right-handed).
Bytes WriteGlb(const Mesh& mesh);

// How an X-Ray shader ("effects\wallmarkblend") blends: from a table of the games' shaders
// (shaders.xr and the R2 .s scripts), and for other names (mods) a guess from the name.
ShaderBlend ShaderBlendFromShader(const std::string& shader);
BlendMode BlendModeFromShader(const std::string& shader);
} // namespace noolith
