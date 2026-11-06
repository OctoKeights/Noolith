#include "NoolithData/Conversion.h"
#include "NoolithData/Paths.h"

#include "NoolithData/Animation.h"
#include "NoolithData/Level.h"
#include "NoolithData/Mesh.h"
#include "NoolithData/Ogf.h"
#include "NoolithData/Text.h"
#include "NoolithData/TextureConversion.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <chrono>
#include <cctype>
#include <fstream>
#include <mutex>
#include <sstream>
#include <thread>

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
    fs::create_directories(path.parent_path());
    std::ofstream f(path, std::ios::binary);
    f.write(static_cast<const char*>(data), static_cast<std::streamsize>(size));
    if (!f)
        throw std::runtime_error("cannot write " + PathToUtf8(path));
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

// Runs work(i) for i in [0, count) on a thread pool, collecting errors.
template <typename Fn>
void Parallel(std::size_t count, unsigned threads, const std::string& step, const ConversionOptions& options, StepReport& report, Fn work)
{
    std::atomic<std::size_t> next{0}, done{0};
    std::mutex mutex;
    auto worker = [&]() {
        for (std::size_t i = next++; i < count; i = next++)
        {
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
        }
    };
    const unsigned n = std::max(1u, threads ? threads : std::thread::hardware_concurrency());
    std::vector<std::thread> pool;
    for (unsigned t = 0; t < n; ++t)
        pool.emplace_back(worker);
    for (auto& t : pool)
        t.join();
    std::sort(report.errors.begin(), report.errors.end());
}

const char* BlendName(BlendMode b)
{
    return b == BlendMode::Masked ? "masked" : b == BlendMode::Translucent ? "translucent" : "opaque";
}
} // namespace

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
                  << BlendName(mesh.materials[m].blend) << "\"}";
            j << "]";
            if (!info.userData.empty())
                j << ", \"userData\": \"" << JsonEscape(ToUtf8(info.userData)) << "\"";
            j << "}";
            entries[i] = {rel, j.str()};
            return bytes;
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::sort(entries.begin(), entries.end(), [](const Entry& a, const Entry& b) { return a.key < b.key; });
    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-models\",\n  \"version\": 1,\n  \"models\": {";
    bool first = true;
    for (const Entry& e : entries)
        if (!e.key.empty())
        {
            json << (first ? "\n" : ",\n") << "    \"" << JsonEscape(ToUtf8(e.key)) << "\": " << e.json;
            first = false;
        }
    json << "\n  }\n}\n";
    const std::string text = json.str();
    WriteBytes(outRoot / "models.json", text.data(), text.size());
    return report;
}

StepReport ConvertAnimations(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const auto files = Matching(vfs, {"meshes\\*.omf"}, options.pattern);
    std::vector<std::string> entries(files.size());

    Parallel(files.size(), options.threads, "animations", options, report, [&](std::size_t i) -> std::uint64_t {
        const VfsFile& f = *files[i];
        try
        {
            const AnimationSet set = ReadMotions(vfs.Read(f));
            const std::string rel = Slashes(ReplaceExtension(f.path, ""));
            const Bytes data = WriteNanim(set);
            WriteBytes(outRoot / PathFromUtf8(rel + ".nanim"), data.data(), data.size());
            std::ostringstream j;
            j << "    \"" << JsonEscape(ToUtf8(rel)) << "\": {\"file\": \"" << JsonEscape(ToUtf8(rel)) << ".nanim\", \"tracks\": "
              << set.tracks.size() << ", \"motions\": [";
            for (std::size_t m = 0; m < set.motions.size(); ++m)
                j << (m ? ", " : "") << "\"" << JsonEscape(ToUtf8(set.motions[m].name)) << "\"";
            j << "]}";
            entries[i] = j.str();
            return data.size();
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::sort(entries.begin(), entries.end());
    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-animations\",\n  \"version\": 2,\n  \"fps\": " << kXrayAnimationFps << ",\n  \"sets\": {";
    bool first = true;
    for (const std::string& e : entries)
        if (!e.empty())
        {
            json << (first ? "\n" : ",\n") << e;
            first = false;
        }
    json << "\n  }\n}\n";
    const std::string text = json.str();
    WriteBytes(outRoot / "animations.json", text.data(), text.size());
    return report;
}

StepReport ConvertPhysics(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    // physics.json: for every skeleton model, its bones' shapes, joints and masses (X-Ray builds a
    // model's physics shell from these: loose props, doors, hanging lamps, bodies).
    StepReport report;
    const auto files = Matching(vfs, {"meshes\\*.ogf", "levels\\*\\meshes\\*.ogf"}, options.pattern);
    std::vector<std::string> entries(files.size());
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
            j << "    \"" << JsonEscape(ToUtf8(Slashes(ReplaceExtension(f.path, "")))) << "\": [";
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
            entries[i] = j.str();
            return data.size();
        }
        catch (const std::exception& e)
        {
            throw std::runtime_error(f.path + ": " + e.what());
        }
    });

    std::sort(entries.begin(), entries.end());
    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-physics\",\n  \"version\": " << kPhysicsVersion << ",\n  \"models\": {";
    bool first = true;
    for (const std::string& e : entries)
        if (!e.empty())
        {
            json << (first ? "\n" : ",\n") << e;
            first = false;
        }
    json << "\n  }\n}\n";
    const std::string text = json.str();
    WriteBytes(outRoot / "physics.json", text.data(), text.size());
    return report;
}

StepReport ConvertLevels(const VirtualFileSystem& vfs, const fs::path& outRoot, const ConversionOptions& options)
{
    StepReport report;
    const std::vector<std::string> names = options.levels.empty() ? ListLevels(vfs) : options.levels;
    // Levels are independent: convert several at once, one per thread (each holds its geometry
    // in memory while it's built, a few GB for the biggest levels).
    std::mutex warningsMutex;
    std::vector<std::string> warnings;
    Parallel(names.size(), options.threads, "levels", options, report, [&](std::size_t i) -> std::uint64_t {
        const std::string& name = names[i];
        try
        {
            const LevelData level = ReadLevel(vfs, name);
            const LevelWriteReport w = WriteLevel(level, outRoot, options.writeGlb);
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
        {"sounds\\*", "spawns\\*", "ai\\*", "anims\\*", "*.ogm", "*.mp4", "*.xr", "levels\\*\\level.ai", "levels\\*\\level.game",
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

    if (options.steps & StepTextures)
    {
        TextureConversionOptions t;
        t.threads = options.threads;
        t.enhance.enabled = options.enhanceTextures;
        t.enhance.gpu = options.gpuTextures;
        if (options.pattern != "*")
            t.pattern = options.pattern;
        if (options.progress)
            t.progress = [&](std::size_t d, std::size_t n) { options.progress("textures", d, n); };
        const TextureConversionReport r = ConvertTextures(vfs, outRoot, t);
        StepReport s;
        s.converted = r.converted;
        s.failed = r.failed;
        s.bytesOut = r.bytesOut;
        s.errors = r.errors;
        report.steps["textures"] = s;
    }
    if (options.steps & StepModels)
        report.steps["models"] = ConvertModels(vfs, outRoot, options);
    if (options.steps & StepAnimations)
        report.steps["animations"] = ConvertAnimations(vfs, outRoot, options);
    if (options.steps & StepPhysics)
        report.steps["physics"] = ConvertPhysics(vfs, outRoot, options);
    if (options.steps & StepLevels)
        report.steps["levels"] = ConvertLevels(vfs, outRoot, options);
    if (options.steps & StepText)
        report.steps["text"] = ConvertText(vfs, outRoot, options);
    if (options.steps & StepCopy)
        report.steps["copy"] = CopyRaw(vfs, outRoot, options);

    report.seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();

    const GameInstall& g = vfs.Install();
    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-converted-data\",\n  \"converter\": \"" << kConverterVersion << "\",\n  \"game\": \""
         << ToShortString(g.game) << "\",\n  \"edition\": \"" << (g.edition == Edition::Enhanced ? "enhanced" : "original")
         << "\",\n  \"patch\": \"" << g.patch << "\",\n  \"store\": \"" << ToString(g.store) << "\",\n  \"source\": \""
         << JsonEscape(PathToUtf8(g.root)) << "\",\n  \"seconds\": " << report.seconds << ",\n  \"steps\": {";
    bool first = true;
    for (const auto& [name, s] : report.steps)
    {
        json << (first ? "\n" : ",\n") << "    \"" << name << "\": {\"converted\": " << s.converted << ", \"failed\": " << s.failed
             << ", \"bytes\": " << s.bytesOut << "}";
        first = false;
    }
    json << "\n  }\n}\n";
    const std::string text = json.str();
    WriteBytes(outRoot / "manifest.json", text.data(), text.size());
    return report;
}
} // namespace noolith
