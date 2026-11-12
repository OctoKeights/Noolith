#include "NoolithData/Conversion.h"
#include "NoolithData/Paths.h"

#include "NoolithData/Animation.h"
#include "NoolithData/FileIo.h"
#include "NoolithData/Json.h"
#include "NoolithData/Level.h"
#include "NoolithData/Mesh.h"
#include "NoolithData/Ogf.h"
#include "NoolithData/Parallel.h"
#include "NoolithData/Text.h"
#include "NoolithData/TextureConversion.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <chrono>
#include <cctype>
#include <mutex>
#include <sstream>

namespace fs = std::filesystem;

namespace noolith
{
namespace
{
std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

std::string Slashes(std::string s)
{
    std::replace(s.begin(), s.end(), '\\', '/');
    return s;
}

std::string ReplaceExtension(const std::string& path, const std::string& ext)
{
    const auto dot = path.rfind('.');
    const auto slash = path.find_last_of("\\/");
    if (dot == std::string::npos || (slash != std::string::npos && dot < slash))
        return path + ext;
    return path.substr(0, dot) + ext;
}

void WriteBytes(const fs::path& path, const void* data, std::size_t size)
{
    WriteFileAtomic(path, data, size);
}

void WriteText(const fs::path& path, const std::string& text)
{
    WriteFileAtomic(path, text.data(), text.size());
}

std::vector<const VfsFile*> Matching(const VirtualFileSystem& vfs, std::initializer_list<const char*> patterns,
    const std::string& filter)
{
    std::vector<const VfsFile*> out;
    for (const auto& [path, file] : vfs.Files())
    {
        if (!WildcardMatch(filter, path))
            continue;
        for (const char* p : patterns)
            if (WildcardMatch(p, path))
            {
                out.push_back(&file);
                break;
            }
    }
    return out;
}

bool AllFiles(const ConversionOptions& options) { return options.pattern == "*"; }

// Runs work(i) for i in [0, count) on `threads` threads (0 = one per core), counting the items that
// throw std::exception as failed. Anything else a worker throws is rethrown here (ParallelFor).
template <typename Fn>
void Parallel(std::size_t count, unsigned threads, const std::string& step, const ConversionOptions& options, StepReport& report, Fn work)
{
    std::atomic<std::size_t> done{0};
    std::mutex mutex;
    ParallelFor(count, threads, [&](std::size_t i) {
        try
        {
            const std::uint64_t bytes = work(i);
            std::lock_guard<std::mutex> lock(mutex);
            ++report.converted;
            report.bytesOut += bytes;
        }
        catch (const std::exception& e)
        {
            std::lock_guard<std::mutex> lock(mutex);
            ++report.failed;
            report.errors.push_back(e.what());
        }
        const std::size_t n = ++done;
        if (options.progress)
        {
            std::lock_guard<std::mutex> lock(mutex);
            options.progress(step, n, count);
        }
    });
    std::sort(report.errors.begin(), report.errors.end());
}

// An index file: {"format", "version", <extra members>, "<member>": {key: entry, ...}}, entries sorted
// by key. A run limited to a pattern keeps the entries of the existing file it didn't redo.
void WriteIndex(const fs::path& path, const char* format, double version, const std::string& extraMembers, const char* member,
    std::map<std::string, std::string> entries, bool mergeExisting)
{
    if (mergeExisting)
        MergeIndexEntries(path, format, version, member, entries);
    std::ostringstream json;
    json << "{\n  \"format\": \"" << format << "\",\n  \"version\": " << version << ",\n" << extraMembers << "  \"" << member << "\": {";
    bool first = true;
    for (const auto& [key, entry] : entries)
    {
        json << (first ? "\n" : ",\n") << "    \"" << JsonEscape(key) << "\": " << entry;
        first = false;
    }
    json << "\n  }\n}\n";
    WriteText(path, json.str());
}

const char* BlendName(const MeshMaterial& m)
{
    if (m.blend == BlendMode::Masked)
        return "masked";
    if (m.blend == BlendMode::Translucent)
        return (m.flags & MaterialAdditive) ? "additive" : (m.flags & MaterialModulate) ? "modulate" : "translucent";
    return "opaque";
}

// ---- manifest.json ----------------------------------------------------------------------------

struct StepInfo
{
    std::uint32_t step;
    const char* name;
    const char* minimumVersion;
};
constexpr StepInfo kSteps[] = {
    {StepTextures, "textures", "0.4.0"},
    {StepModels, "models", "0.4.1"}, // 0.4.1: blend modes from the table of the games' shaders
    {StepAnimations, "animations", "0.4.0"},
    {StepPhysics, "physics", "0.4.0"},
    {StepLevels, "levels", "0.4.1"}, // 0.4.1: blend modes from the table of the games' shaders
    {StepText, "text", "0.4.0"},
    {StepCopy, "copy", "0.4.3"}, // 0.4.2: the UI fonts' character tables (textures\ui\*.ini); 0.4.3: game.graph
};

constexpr int kManifestVersion = 2;

// -1, 0 or 1 as version a ("0.4.1") is older than, the same as or newer than b.
int CompareVersions(const std::string& a, const std::string& b)
{
    std::size_t i = 0, j = 0;
    while (i < a.size() || j < b.size())
    {
        unsigned long x = 0, y = 0;
        while (i < a.size() && a[i] != '.')
            x = x * 10 + static_cast<unsigned long>(std::isdigit(static_cast<unsigned char>(a[i])) ? a[i] - '0' : 0), ++i;
        while (j < b.size() && b[j] != '.')
            y = y * 10 + static_cast<unsigned long>(std::isdigit(static_cast<unsigned char>(b[j])) ? b[j] - '0' : 0), ++j;
        if (x != y)
            return x < y ? -1 : 1;
        ++i;
        ++j;
    }
    return 0;
}

struct ManifestStep
{
    std::string converter; // version that ran the step
    bool complete = false; // every file and level, not limited to a pattern or some levels
    std::string source;    // the install's SourceFingerprint it was converted from (empty: from before fingerprints)
    std::uint64_t converted = 0, failed = 0, bytes = 0;
};
using ManifestSteps = std::map<std::string, ManifestStep>;

// The steps recorded in <outRoot>/manifest.json; nothing if there is none (or it can't be read).
ManifestSteps ReadManifestSteps(const fs::path& outRoot, bool* found = nullptr)
{
    ManifestSteps steps;
    if (found)
        *found = false;
    const std::string text = ReadTextFile(outRoot / "manifest.json");
    if (text.empty())
        return steps;
    if (found)
        *found = true;
    const std::optional<JsonValue> root = ParseJson(text);
    if (!root || root->type != JsonValue::Type::Object || root->StringOr("format") != "noolith-converted-data")
        return steps;
    const JsonValue* list = root->Find("steps");
    if (!list || list->type != JsonValue::Type::Object)
        return steps;
    // Version 1 (no "manifestVersion"): one "converter" for the run, which converted the steps it lists.
    const bool perStep = root->NumberOr("manifestVersion", 1) >= 2;
    const std::string runVersion = root->StringOr("converter");
    for (const auto& [name, entry] : list->object)
    {
        if (entry.type != JsonValue::Type::Object || !StepFromName(name))
            continue;
        ManifestStep s;
        s.converter = perStep ? entry.StringOr("converter") : runVersion;
        s.complete = perStep ? entry.BoolOr("complete") : true;
        s.source = entry.StringOr("sourceFingerprint");
        s.converted = static_cast<std::uint64_t>(entry.NumberOr("converted"));
        s.failed = static_cast<std::uint64_t>(entry.NumberOr("failed"));
        s.bytes = static_cast<std::uint64_t>(entry.NumberOr("bytes"));
        steps[name] = s;
    }
    return steps;
}

// A step converted from the install as it was before a change: both fingerprints known and different.
bool SourceDiffers(const ManifestStep& step, const std::string& sourceFingerprint)
{
    return !sourceFingerprint.empty() && !step.source.empty() && step.source != sourceFingerprint;
}

// The required steps that aren't recorded as complete at a version this converter accepts, from
// the install as it is now (sourceFingerprint; empty = not compared).
std::uint32_t OutdatedSteps(const ManifestSteps& steps, const std::string& sourceFingerprint, bool* sourceChanged = nullptr)
{
    std::uint32_t outdated = 0;
    for (const StepInfo& info : kSteps)
    {
        const auto it = steps.find(info.name);
        if (it == steps.end() || !it->second.complete || CompareVersions(it->second.converter, info.minimumVersion) < 0 ||
            CompareVersions(it->second.converter, kConverterVersion) > 0)
            outdated |= info.step;
        else if (SourceDiffers(it->second, sourceFingerprint))
        {
            outdated |= info.step;
            if (sourceChanged && (info.step & StepRequired))
                *sourceChanged = true;
        }
    }
    return outdated & StepRequired;
}

void WriteManifest(const fs::path& outRoot, const VirtualFileSystem& vfs, const ManifestSteps& steps, const std::string& sourceFingerprint,
    bool inProgress, double seconds)
{
    const GameInstall& g = vfs.Install();
    const bool current = !inProgress && OutdatedSteps(steps, sourceFingerprint) == 0;
    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-converted-data\",\n  \"manifestVersion\": " << kManifestVersion << ",\n";
    // Only complete, current data names a converter (older builds compare just this).
    if (current)
        json << "  \"converter\": \"" << kConverterVersion << "\",\n";
    json << "  \"inProgress\": " << (inProgress ? "true" : "false") << ",\n  \"game\": \"" << ToShortString(g.game)
         << "\",\n  \"edition\": \"" << (g.edition == Edition::Enhanced ? "enhanced" : "original") << "\",\n  \"patch\": \""
         << JsonEscape(g.patch) << "\",\n  \"store\": \"" << ToString(g.store) << "\",\n  \"source\": \"" << JsonEscape(PathToUtf8(g.root))
         << "\",\n  \"seconds\": " << seconds << ",\n  \"steps\": {";
    bool first = true;
    for (const auto& [name, s] : steps)
    {
        json << (first ? "\n" : ",\n") << "    \"" << name << "\": {\"converter\": \"" << JsonEscape(s.converter)
             << "\", \"complete\": " << (s.complete ? "true" : "false");
        if (!s.source.empty())
            json << ", \"sourceFingerprint\": \"" << JsonEscape(s.source) << "\"";
        json << ", \"converted\": " << s.converted
             << ", \"failed\": " << s.failed << ", \"bytes\": " << s.bytes << "}";
        first = false;
    }
    json << "\n  }\n}\n";
    WriteText(outRoot / "manifest.json", json.str());
}
} // namespace

const char* StepName(std::uint32_t step)
{
    for (const StepInfo& info : kSteps)
        if (info.step == step)
            return info.name;
    return nullptr;
}

std::uint32_t StepFromName(const std::string& name)
{
    for (const StepInfo& info : kSteps)
        if (name == info.name)
            return info.step;
    return 0;
}

const char* StepMinimumVersion(std::uint32_t step)
{
    for (const StepInfo& info : kSteps)
        if (info.step == step)
            return info.minimumVersion;
    return kConverterVersion;
}

DataStatus ReadDataStatus(const fs::path& outRoot, const std::string& sourceFingerprint)
{
    DataStatus status;
    try
    {
        bool found = false;
        const ManifestSteps steps = ReadManifestSteps(outRoot, &found);
        status.outdatedSteps = OutdatedSteps(steps, sourceFingerprint, &status.sourceChanged);
        if (!found || steps.empty())
            status.state = DataState::Missing;
        else
            status.state = status.outdatedSteps ? DataState::Outdated : DataState::Current;
        if (status.state == DataState::Current)
        {
            // The version that made it: the newest step (they are all accepted by this version).
            for (const auto& [name, s] : steps)
                if (StepFromName(name) & StepRequired)
                    if (status.converter.empty() || CompareVersions(s.converter, status.converter) > 0)
                        status.converter = s.converter;
        }
    }
    catch (const std::exception&)
    {
        status = DataStatus{};
        status.state = DataState::Outdated;
    }
    return status;
}

std::optional<GameInstall> ConvertedFrom(const fs::path& outRoot)
{
    try
    {
        const std::optional<JsonValue> root = ParseJson(ReadTextFile(outRoot / "manifest.json"));
        if (!root || root->type != JsonValue::Type::Object || root->StringOr("format") != "noolith-converted-data")
            return std::nullopt;
        const std::string source = root->StringOr("source");
        if (source.empty())
            return std::nullopt;
        return IdentifyInstall(PathFromUtf8(source));
    }
    catch (const std::exception&)
    {
        return std::nullopt;
    }
}

StepReport ConvertModels(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    // Level-embedded models (breakables) are converted too; they live under levels\<name>\meshes.
    const auto files = Matching(vfs, {"meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"}, options.pattern);
    struct Entry
    {
        std::string key, json;
    };
    std::vector<Entry> entries(files.size());

    Parallel(files.size(), options.threads, "models", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        try
        {
            OgfModelInfo info;
            const Mesh mesh = ReadOgf(vfs.Read(f), &info);
            const std::string rel = Slashes(ReplaceExtension(f.path, ""));
            const Bytes nmesh = WriteNmesh(mesh);
            WriteBytes(outRoot / PathFromUtf8(rel + ".nmesh"), nmesh.data(), nmesh.size());
            std::uint64_t bytes = nmesh.size();
            if (options.writeGlb)
            {
                const Bytes glb = WriteGlb(mesh);
                WriteBytes(outRoot / PathFromUtf8(rel + ".glb"), glb.data(), glb.size());
                bytes += glb.size();
            }

            std::ostringstream j;
            j << "{\"file\": \"" << JsonEscape(ToUtf8(rel)) << ".nmesh\", \"type\": " << static_cast<int>(info.type)
              << ", \"vertices\": " << mesh.vertices.size() << ", \"triangles\": " << mesh.TriangleCount()
              << ", \"bones\": " << mesh.bones.size() << ", \"skinned\": " << (mesh.skin.empty() ? "false" : "true");
            if (!info.motionRefs.empty())
                j << ", \"motions\": \"" << JsonEscape(ToUtf8(Slashes(info.motionRefs))) << "\"";
            j << ", \"materials\": [";
            for (std::size_t m = 0; m < mesh.materials.size(); ++m)
                j << (m ? ", " : "") << "{\"shader\": \"" << JsonEscape(ToUtf8(Slashes(mesh.materials[m].shader)))
                  << "\", \"textures\": \"" << JsonEscape(ToUtf8(mesh.materials[m].textures)) << "\", \"blend\": \""
                  << BlendName(mesh.materials[m]) << "\"}";
            j << "]";
            if (!info.userData.empty())
                j << ", \"userData\": \"" << JsonEscape(ToUtf8(info.userData)) << "\"";
            j << "}";
            entries[i] = {ToUtf8(rel), j.str()};
            return bytes;
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::map<std::string, std::string> index;
    for (Entry& e : entries)
        if (!e.key.empty())
            index[e.key] = std::move(e.json);
    WriteIndex(outRoot / "models.json", "noolith-models", 1, "", "models", std::move(index), !AllFiles(options));
    return report;
}

StepReport ConvertAnimations(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const auto files = Matching(vfs, {"meshes\\*.omf"}, options.pattern);
    std::vector<std::pair<std::string, std::string>> entries(files.size());

    Parallel(files.size(), options.threads, "animations", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        try
        {
            const AnimationSet set = ReadMotions(vfs.Read(f));
            const std::string rel = Slashes(ReplaceExtension(f.path, ""));
            const Bytes data = WriteNanim(set);
            WriteBytes(outRoot / PathFromUtf8(rel + ".nanim"), data.data(), data.size());
            std::ostringstream j;
            j << "{\"file\": \"" << JsonEscape(ToUtf8(rel)) << ".nanim\", \"tracks\": " << set.tracks.size() << ", \"motions\": [";
            for (std::size_t m = 0; m < set.motions.size(); ++m)
                j << (m ? ", " : "") << "\"" << JsonEscape(ToUtf8(set.motions[m].name)) << "\"";
            j << "]}";
            entries[i] = {ToUtf8(rel), j.str()};
            return data.size();
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::map<std::string, std::string> index;
    for (auto& [key, json] : entries)
        if (!key.empty())
            index[key] = std::move(json);
    std::ostringstream fps;
    fps << "  \"fps\": " << kXrayAnimationFps << ",\n";
    WriteIndex(outRoot / "animations.json", "noolith-animations", 2, fps.str(), "sets", std::move(index), !AllFiles(options));
    return report;
}

StepReport ConvertPhysics(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    // physics.json: for every skeleton model, its bones' shapes, joints and masses (X-Ray builds a
    // model's physics shell from these: loose props, doors, hanging lamps, bodies).
    StepReport report;
    const auto files = Matching(vfs, {"meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"}, options.pattern);
    std::vector<std::pair<std::string, std::string>> entries(files.size());
    auto fin = [](float v) { return std::isfinite(v) ? v : 0.0f; }; // no nan/inf in the JSON
    auto vec = [&](std::ostringstream& j, const float* v, int n) {
        j << "[";
        for (int i = 0; i < n; ++i)
            j << (i ? ", " : "") << fin(v[i]);
        j << "]";
    };
    Parallel(files.size(), options.threads, "physics", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        try
        {
            const Bytes data = vfs.Read(f);
            const std::vector<BonePhysics> bones = ReadOgfPhysics(data);
            if (bones.empty())
                return data.size();
            std::ostringstream j;
            j << "[";
            for (std::size_t b = 0; b < bones.size(); ++b)
            {
                const BonePhysics& p = bones[b];
                j << (b ? ",\n      " : "\n      ") << "{\"name\": \"" << JsonEscape(ToUtf8(p.name)) << "\", \"parent\": \""
                  << JsonEscape(ToUtf8(p.parent)) << "\", \"material\": \"" << JsonEscape(ToUtf8(Slashes(p.material)))
                  << "\", \"shape\": " << p.shapeType << ", \"shapeFlags\": " << p.shapeFlags;
                if (p.shapeType == 1)
                {
                    j << ", \"box\": {\"rotation\": ";
                    vec(j, p.boxRotation, 4);
                    j << ", \"center\": ";
                    vec(j, p.boxCenter, 3);
                    j << ", \"half\": ";
                    vec(j, p.boxHalf, 3);
                    j << "}";
                }
                else if (p.shapeType == 2)
                {
                    j << ", \"sphere\": {\"center\": ";
                    vec(j, p.sphereCenter, 3);
                    j << ", \"radius\": " << fin(p.sphereRadius) << "}";
                }
                else if (p.shapeType == 3)
                {
                    j << ", \"cylinder\": {\"center\": ";
                    vec(j, p.cylinderCenter, 3);
                    j << ", \"direction\": ";
                    vec(j, p.cylinderDirection, 3);
                    j << ", \"height\": " << fin(p.cylinderHeight) << ", \"radius\": " << fin(p.cylinderRadius) << "}";
                }
                j << ", \"joint\": " << p.jointType << ", \"limits\": [";
                for (int a = 0; a < 3; ++a)
                {
                    j << (a ? ", " : "");
                    vec(j, p.limits[a], 4);
                }
                j << "], \"spring\": " << fin(p.spring) << ", \"damping\": " << fin(p.damping) << ", \"ikFlags\": " << p.ikFlags
                  << ", \"breakForce\": " << fin(p.breakForce) << ", \"breakTorque\": " << fin(p.breakTorque) << ", \"friction\": " << fin(p.friction)
                  << ", \"mass\": " << fin(p.mass) << ", \"centerOfMass\": ";
                vec(j, p.centerOfMass, 3);
                j << "}";
            }
            j << "]";
            entries[i] = {ToUtf8(Slashes(ReplaceExtension(f.path, ""))), j.str()};
            return data.size();
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::map<std::string, std::string> index;
    for (auto& [key, json] : entries)
        if (!key.empty())
            index[key] = std::move(json);
    WriteIndex(outRoot / "physics.json", "noolith-physics", kPhysicsVersion, "", "models", std::move(index), !AllFiles(options));
    return report;
}

StepReport ConvertLevels(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const std::vector<std::string> names = options.levels.empty() ? ListLevels(vfs) : options.levels;
    // Each level holds its geometry in memory while it's built (a few GB for the biggest ones), so
    // at most two are converted at once; they share the cores for their own encoding work.
    const unsigned cores = ThreadCount(options.threads);
    const unsigned atOnce = std::min(2u, cores);
    const unsigned perLevel = std::max(1u, cores / atOnce);
    std::mutex warningsMutex;
    std::vector<std::string> warnings;
    Parallel(names.size(), atOnce, "levels", options, report, [&](std::size_t i) -> std::uint64_t {
        const std::string& name = names[i];
        try
        {
            const LevelData level = ReadLevel(vfs, name, 10000.0f, perLevel);
            const LevelWriteReport w = WriteLevel(level, outRoot, options.writeGlb, perLevel);
            std::lock_guard<std::mutex> lock(warningsMutex);
            for (const std::string& warning : level.warnings)
                warnings.push_back(name + ": " + warning);
            return w.bytes;
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(name + ": " + e.what());
        }
    });
    std::sort(warnings.begin(), warnings.end());
    report.errors.insert(report.errors.end(), warnings.begin(), warnings.end());
    return report;
}

StepReport ConvertText(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const auto files = Matching(vfs, {"config\\*", "configs\\*", "scripts\\*"}, options.pattern);
    Parallel(files.size(), options.threads, "text", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        const Bytes raw = vfs.Read(f);
        const std::string ext = Lower(PathToUtf8(PathFromUtf8(f.path).extension()));
        const bool isText = ext == ".ltx" || ext == ".xml" || ext == ".script" || ext == ".txt" || ext == ".lua";
        if (!isText)
        {
            WriteBytes(outRoot / PathFromUtf8(Slashes(f.path)), raw.data(), raw.size());
            return raw.size();
        }
        std::string text = ToUtf8(std::string(raw.begin(), raw.end()));
        if (ext == ".xml")
        {
            // The XML declaration still says windows-1251 in the originals.
            const std::string lower = Lower(text.substr(0, std::min<std::size_t>(text.size(), 200)));
            const auto pos = lower.find("encoding=\"windows-1251\"");
            if (pos != std::string::npos)
                text.replace(pos, std::string("encoding=\"windows-1251\"").size(), "encoding=\"utf-8\"");
        }
        WriteBytes(outRoot / PathFromUtf8(Slashes(f.path)), text.data(), text.size());
        return text.size();
    });
    return report;
}

StepReport CopyRaw(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const auto files = Matching(vfs,
        {"game.graph", "sounds\\*", "spawns\\*", "ai\\*", "anims\\*", "*.ogm", "*.mp4", "*.xr", "textures\\ui\\*.ini", "levels\\*\\level.ai", "levels\\*\\level.game",
            "levels\\*\\level.spawn", "levels\\*\\level.gct", "levels\\*\\level.graph", "levels\\*\\level.ltx",
            "levels\\*\\level.ps_static", "levels\\*\\level.snd_static", "levels\\*\\level.env_mod", "levels\\*\\level.snd_env", "levels\\*\\level.fog_vol",
            "levels\\*\\level.details", "levels\\*\\level.hom", "levels\\*\\level.som", "levels\\*\\level_rs.spawn"},
        options.pattern);
    Parallel(files.size(), options.threads, "copy", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        const Bytes raw = vfs.Read(f);
        WriteBytes(outRoot / PathFromUtf8(Slashes(f.path)), raw.data(), raw.size());
        return raw.size();
    });
    return report;
}

ConversionReport ConvertInstall(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    ConversionReport report;
    const auto start = std::chrono::steady_clock::now();
    fs::create_directories(outRoot);
    // What the install is made of now: each step this run converts records it (ReadDataStatus).
    const std::string fingerprint = VirtualFileSystem::SourceFingerprint(vfs.Install());

    // The steps this run redoes leave the manifest first: until a step has finished, its files
    // are a mix of old and new, and an interrupted run must not leave the data looking current.
    ManifestSteps manifest = ReadManifestSteps(outRoot);
    const ManifestSteps previous = manifest;
    for (const StepInfo& info : kSteps)
        if (options.steps & info.step)
            manifest.erase(info.name);
    WriteManifest(outRoot, vfs, manifest, fingerprint, true, 0.0);

    // A step limited to a pattern or to some levels completes the data only if it was complete
    // at this version before (its other files are still there and its index was merged).
    auto record = [&](std::uint32_t step, const StepReport& s) {
        const char* name = StepName(step);
        const bool limited = !AllFiles(options) || (step == StepLevels && !options.levels.empty());
        ManifestStep m;
        m.converter = kConverterVersion;
        m.source = fingerprint;
        m.complete = true;
        if (limited)
        {
            const auto it = previous.find(name);
            m.complete = it != previous.end() && it->second.complete && it->second.converter == kConverterVersion &&
                !SourceDiffers(it->second, fingerprint);
        }
        m.converted = s.converted;
        m.failed = s.failed;
        m.bytes = s.bytesOut;
        manifest[name] = m;
        report.steps[name] = s;
        WriteManifest(outRoot, vfs, manifest, fingerprint, true, 0.0);
    };

    if (options.steps & StepTextures)
    {
        TextureConversionOptions t;
        t.threads = options.threads;
        t.enhance.enabled = options.enhanceTextures;
        t.enhance.gpu = options.gpuTextures;
        if (!AllFiles(options))
            t.pattern = options.pattern;
        if (options.progress)
            t.progress = [&](std::size_t d, std::size_t n) { options.progress("textures", d, n); };
        const TextureConversionReport r = ConvertTextures(vfs, outRoot, t);
        StepReport s;
        s.converted = r.converted;
        s.failed = r.failed;
        s.bytesOut = r.bytesOut;
        s.errors = r.errors;
        record(StepTextures, s);
    }
    if (options.steps & StepModels)
        record(StepModels, ConvertModels(vfs, outRoot, options));
    if (options.steps & StepAnimations)
        record(StepAnimations, ConvertAnimations(vfs, outRoot, options));
    if (options.steps & StepPhysics)
        record(StepPhysics, ConvertPhysics(vfs, outRoot, options));
    if (options.steps & StepLevels)
        record(StepLevels, ConvertLevels(vfs, outRoot, options));
    if (options.steps & StepText)
        record(StepText, ConvertText(vfs, outRoot, options));
    if (options.steps & StepCopy)
        record(StepCopy, CopyRaw(vfs, outRoot, options));

    report.warnings = vfs.CrcMismatches();
    report.seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
    WriteManifest(outRoot, vfs, manifest, fingerprint, false, report.seconds);
    return report;
}
} // namespace noolith
