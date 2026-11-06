#pragma once

#include "NoolithData/Export.h"

// The install-time pipeline: converts everything Noolith needs from one game install.
//
// Output layout under <out> (normally <Noolith>/ConvertedData/<soc|cs|cop>_<original|ee>/):
//   manifest.json                 game, edition, converter version, per-step counts
//   textures.json, *.ntex         textures (see TextureConversion.h)
//   models.json, meshes/**.nmesh  models (see Ogf.h / Mesh.h)
//   animations.json, **.nanim     skeletal animations (see Animation.h)
//   levels/<name>/...             levels (see Level.h)
//   config(s)/**, scripts/**      configs, UI layouts, text and Lua scripts, re-encoded as UTF-8
//   sounds/**, spawns/**, ai/**   copied unchanged (sound .ogg, spawn and AI graphs)
//   levels/<name>/level.(ai|game|spawn|...)   per-level gameplay data, copied unchanged

#include "NoolithData/TextureEnhance.h"
#include "NoolithData/VirtualFileSystem.h"

#include <cstdint>
#include <filesystem>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
constexpr const char* kConverterVersion = "0.4.0";
// physics.json layout version (the Unreal side reconverts the physics step when it is older).
constexpr int kPhysicsVersion = 1;

enum ConversionSteps : std::uint32_t
{
    StepTextures = 1u << 0,
    StepModels = 1u << 1,
    StepAnimations = 1u << 2,
    StepLevels = 1u << 3,
    StepText = 1u << 4,
    StepCopy = 1u << 5,
    StepPhysics = 1u << 6, // the skeletons' bone shapes, joints and masses (physics.json)
    StepAll = 0xFFFFFFFFu,
};

struct ConversionOptions
{
    std::uint32_t steps = StepAll;
    std::string pattern = "*";      // limits models/animations/text/copy to matching game paths
    std::vector<std::string> levels; // empty = every level
    bool writeGlb = false;          // also write .glb copies of models and level cells
    bool enhanceTextures = true;    // 2x upscale + subtle sharpen/contrast on textures (TextureEnhance.h)
    GpuTextureFn gpuTextures;       // optional: do that on the graphics card
    unsigned threads = 0;
    // Progress: step name, items done, items total.
    std::function<void(const std::string&, std::size_t, std::size_t)> progress;
};

struct StepReport
{
    std::size_t converted = 0;
    std::size_t failed = 0;
    std::uint64_t bytesOut = 0;
    std::vector<std::string> errors;
};

struct ConversionReport
{
    std::map<std::string, StepReport> steps; // "textures", "models", ...
    double seconds = 0;
};

NOOLITH_DATA_API ConversionReport ConvertInstall(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot,
    const ConversionOptions& options = {});

// Individual steps (also used by the CLI).
NOOLITH_DATA_API StepReport ConvertModels(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
NOOLITH_DATA_API StepReport ConvertAnimations(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
NOOLITH_DATA_API StepReport ConvertPhysics(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
NOOLITH_DATA_API StepReport ConvertLevels(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
NOOLITH_DATA_API StepReport ConvertText(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
NOOLITH_DATA_API StepReport CopyRaw(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const ConversionOptions& options);
} // namespace noolith
