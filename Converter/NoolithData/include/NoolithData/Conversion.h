#pragma once

#include "NoolithData/Export.h"

// The install-time pipeline: converts everything Noolith needs from one game install.
//
// Output layout under <out> (normally <Noolith>/ConvertedData/<soc|cs|cop>_<original|ee>/):
//   manifest.json                 game, edition, and per step: converter version, complete or not, counts
//                                 (written first as "inProgress", last when the run is over)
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
#include <optional>
#include <string>
#include <vector>

namespace noolith
{
constexpr const char* kConverterVersion = "0.4.3";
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
    // The steps a game's data needs before it is usable.
    StepRequired = StepTextures | StepModels | StepAnimations | StepPhysics | StepLevels | StepText | StepCopy,
};

// The step's name in manifest.json and on the command line ("textures", ...), or nullptr.
NOOLITH_DATA_API const char* StepName(std::uint32_t step);
// The step for a name, or 0.
NOOLITH_DATA_API std::uint32_t StepFromName(const std::string& name);
// The oldest converter version whose output of a step this version still uses as it is. A step's
// entry is raised when the step's output changes, so only that step is out of date afterwards.
NOOLITH_DATA_API const char* StepMinimumVersion(std::uint32_t step);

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
    std::vector<std::string> warnings;       // e.g. archive files whose CRC doesn't match (read anyway, as the game does)
    double seconds = 0;
};

// State of converted data (<out>/manifest.json).
enum class DataState
{
    Missing,  // never converted (or no step finished)
    Outdated, // a required step is missing, was limited to some files or levels, was interrupted,
              // or was made by a converter older than StepMinimumVersion
    Current,
};
struct DataStatus
{
    DataState state = DataState::Missing;
    std::uint32_t outdatedSteps = StepRequired; // the required steps that need converting again
    std::string converter;                      // version that made the data, when it is complete
    bool sourceChanged = false;                 // a step was converted from the install as it was before a change
};
// Reads <outRoot>/manifest.json. Manifests from before per-step versions (no "manifestVersion")
// count each step they list as made by their "converter", completely. Never throws.
// sourceFingerprint: the install's VirtualFileSystem::SourceFingerprint now, or empty not to
// compare. Each step records the fingerprint it was converted from, and one that differs makes the
// step outdated (a patch or a mod changed the game's files). Steps recorded before fingerprints
// existed are taken as converted from the install as it is.
NOOLITH_DATA_API DataStatus ReadDataStatus(const std::filesystem::path& outRoot, const std::string& sourceFingerprint = {});
// The install <outRoot>/manifest.json says the data was converted from ("source"), if that folder
// is still a recognised install. Never throws.
NOOLITH_DATA_API std::optional<GameInstall> ConvertedFrom(const std::filesystem::path& outRoot);

// Runs the chosen steps. manifest.json keeps the other steps' entries from earlier runs, so data
// only counts as current once every required step has run completely at this version. Runs limited
// to a pattern or to some levels merge their entries into the existing models.json, textures.json,
// animations.json and physics.json.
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
