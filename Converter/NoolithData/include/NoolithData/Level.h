#pragma once

// X-Ray compiled levels (levels\<name>\level, level.geom, level.cform) -> Noolith level data.
// Based on OpenXRay Common/LevelStructure.hpp, Layers/xrRender_R2/r2_loader.cpp, FVisual.cpp,
// FProgressive.cpp, FTreeVisual.cpp, Light_DB.cpp and xrCDB/xr_area.cpp (MIT, OpenXRay contributors).
//
// Output (<out>/levels/<name>/):
//   level.json            manifest: cells, tree groups with instance transforms, collision, lights
//   cell_<x>_<y>.nmesh    static geometry merged per 100 m grid cell, one section per material,
//                         uv1 = lightmap UV, vertex colour = baked light (RGB) + sun/hemi (A)
//   tree_<n>.nmesh        one mesh per tree type, in its own space (placed by instance transforms)
//   collision_<x>_<y>.nmesh   collision geometry (level.cform) per cell, collision-only
//
// All positions are in Unreal space (cm, X forward, Y right, Z up).

#include "NoolithData/Mesh.h"
#include "NoolithData/VirtualFileSystem.h"

#include <array>
#include <filesystem>
#include <string>
#include <vector>

namespace noolith
{
struct LevelLight
{
    std::uint32_t type = 1;         // 1 point, 2 spot, 3 directional (sun)
    float color[3] = {1, 1, 1};     // linear RGB (X-Ray "diffuse")
    float position[3] = {};         // Unreal space, cm
    float direction[3] = {};        // Unreal space
    float range = 0;                // cm
    std::uint32_t controller = 0;   // X-Ray light controller (light group) id
};

struct LevelTreeGroup
{
    Mesh mesh;                                   // tree geometry in its own space
    std::vector<std::array<float, 12>> instances; // row-major 3x4 transforms (rows: X, Y, Z axes, translation), Unreal space
};

struct LevelCell
{
    int x = 0, y = 0;
    Mesh mesh;
};

struct LevelData
{
    std::string name;
    std::uint16_t xrlcVersion = 0;
    std::vector<LevelCell> cells;
    std::vector<LevelTreeGroup> trees;
    std::vector<LevelCell> collision;
    std::vector<LevelLight> lights;
    std::size_t visualsTotal = 0;
    std::size_t visualsSkipped = 0;
    std::vector<std::string> warnings;
};

// Level names in an install (folders under levels\ that have a compiled "level" file).
std::vector<std::string> ListLevels(const VirtualFileSystem& vfs);

// Reads a level. cellSize in cm (default 100 m); threads: how many to use (0 = one per core).
// Throws std::runtime_error.
LevelData ReadLevel(const VirtualFileSystem& vfs, const std::string& levelName, float cellSize = 10000.0f, unsigned threads = 0);

struct LevelWriteReport
{
    std::size_t files = 0;
    std::uint64_t bytes = 0;
    std::size_t triangles = 0;
    std::size_t collisionTriangles = 0;
    std::size_t treeInstances = 0;
};

// Writes level.json and the .nmesh files to <outRoot>/levels/<name>/ (plus .glb copies if asked),
// encoding them on `threads` threads (0 = one per core). level.json is written last. Throws
// std::runtime_error if a file can't be written.
LevelWriteReport WriteLevel(const LevelData& level, const std::filesystem::path& outRoot, bool writeGlb = false, unsigned threads = 0);
} // namespace noolith
