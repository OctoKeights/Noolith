#include "NoolithData/TextureConversion.h"
#include "NoolithData/Paths.h"

#include "NoolithData/Text.h"
#include "NoolithData/Texture.h"

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <fstream>
#include <mutex>
#include <sstream>
#include <thread>

namespace fs = std::filesystem;

namespace noolith
{
namespace
{
std::string StripExtension(const std::string& path)
{
    const auto dot = path.rfind('.');
    const auto slash = path.find_last_of("\\/");
    if (dot == std::string::npos || (slash != std::string::npos && dot < slash))
        return path;
    return path.substr(0, dot);
}

// Texture names inside textures.ltx and .thm files are relative to textures\.
std::string KeyFromTextureName(const std::string& name)
{
    std::string n = NormalizeGamePath(name);
    if (n.rfind("textures\\", 0) != 0 && n.rfind("levels\\", 0) != 0)
        n = "textures\\" + n;
    return TextureKey(n);
}

std::string FormatFloat(float v)
{
    char buf[32];
    std::snprintf(buf, sizeof buf, "%g", static_cast<double>(v));
    return buf;
}

// Reads textures.ltx files ([association] = detail textures, [specification] = bump + material).
void ApplyTexturesLtx(const std::string& text, const std::string& keyPrefix, std::map<std::string, TextureParams>& params,
    std::size_t& count)
{
    const Ltx ltx(ToUtf8(text));
    if (const Ltx::Section* assoc = ltx.Find("association"))
    {
        for (const auto& [name, value] : *assoc)
        {
            // "detail\detail_grnd_grass, 5.000000 usage[diffuse_or_bump]"
            TextureParams& p = params[keyPrefix + TextureKey(name)];
            const auto comma = value.find(',');
            p.detailName = KeyFromTextureName(value.substr(0, comma));
            if (comma != std::string::npos)
                p.detailScale = std::strtof(value.c_str() + comma + 1, nullptr);
            for (const char* usage : {"diffuse_or_bump", "bump", "diffuse"})
                if (value.find(std::string("usage[") + usage + "]") != std::string::npos)
                {
                    p.detailUsage = usage;
                    break;
                }
            ++count;
        }
    }
    if (const Ltx::Section* spec = ltx.Find("specification"))
    {
        for (const auto& [name, value] : *spec)
        {
            // "bump_mode[use:wood\wood_board1_bump], material[2.00]"
            TextureParams& p = params[keyPrefix + TextureKey(name)];
            const auto use = value.find("bump_mode[use:");
            if (use != std::string::npos)
            {
                const auto start = use + std::string("bump_mode[use:").size();
                p.bumpName = KeyFromTextureName(value.substr(start, value.find(']', start) - start));
            }
            const auto mat = value.find("material[");
            if (mat != std::string::npos)
                p.material = std::strtof(value.c_str() + mat + 9, nullptr);
            ++count;
        }
    }
}

struct Converted
{
    std::string key;
    std::string file;
    TextureImage info;  // pixel data released after writing
    TextureRole role = TextureRole::Diffuse;
    const TextureParams* params = nullptr;
};
} // namespace

std::string TextureKey(const std::string& gamePath)
{
    std::string key = StripExtension(NormalizeGamePath(gamePath));
    std::replace(key.begin(), key.end(), '\\', '/');
    return key;
}

TextureConversionReport ConvertTextures(const VirtualFileSystem& vfs, const fs::path& outRoot,
    const TextureConversionOptions& options)
{
    TextureConversionReport report;

    // 1. Texture parameters: textures.ltx first, then .thm files (more specific) on top.
    std::map<std::string, TextureParams> params;
    for (const auto& [path, file] : vfs.Files())
    {
        if (!WildcardMatch("*textures.ltx", path))
            continue;
        const Bytes data = vfs.Read(file);
        // Names in textures\textures.ltx are relative to textures\; in levels\x\textures.ltx to that level.
        const std::string dir = path.substr(0, path.rfind('\\') + 1);
        ApplyTexturesLtx(std::string(data.begin(), data.end()), TextureKey(dir), params, report.paramsFromLtx);
    }
    for (const auto& [path, file] : vfs.Files())
    {
        if (!WildcardMatch("*.thm", path))
            continue;
        if (auto thm = ReadThm(vfs.Read(file)))
        {
            if (!thm->bumpName.empty())
                thm->bumpName = KeyFromTextureName(thm->bumpName);
            if (!thm->detailName.empty())
                thm->detailName = KeyFromTextureName(thm->detailName);
            TextureParams& p = params[TextureKey(path)];
            if (thm->thmType)
                p.thmType = thm->thmType;
            if (!thm->bumpName.empty())
                p.bumpName = thm->bumpName;
            if (!thm->detailName.empty())
            {
                p.detailName = thm->detailName;
                p.detailScale = thm->detailScale;
            }
            if (thm->material)
                p.material = thm->material;
            ++report.paramsFromThm;
        }
    }

    // 2. Convert in parallel.
    std::vector<const VfsFile*> work;
    for (const auto& [path, file] : vfs.Files())
        if (WildcardMatch("*.dds", path) && WildcardMatch(options.pattern, path))
            work.push_back(&file);

    std::vector<Converted> results(work.size());
    std::vector<std::string> errors(work.size());
    std::atomic<std::size_t> next{0}, done{0};
    std::atomic<std::uint64_t> bytesIn{0}, bytesOut{0};
    std::atomic<std::size_t> enhanced{0};
    std::mutex progressMutex;

    auto worker = [&]() {
        for (std::size_t i = next++; i < work.size(); i = next++)
        {
            const VfsFile& file = *work[i];
            try
            {
                const Bytes dds = vfs.Read(file);
                TextureImage image = ReadDds(dds);
                Converted& c = results[i];
                c.key = TextureKey(file.path);
                auto pit = params.find(c.key);
                if (pit == params.end() && c.key.rfind("levels/", 0) == 0)
                {
                    // Level textures are found by their name relative to textures\ too (X-Ray looks
                    // in $level$ first): "levels/zaton/terrain/terrain_zaton" has its textures.ltx
                    // entry as "terrain\terrain_zaton".
                    const auto slash = c.key.find('/', 7);
                    if (slash != std::string::npos)
                        pit = params.find("textures/" + c.key.substr(slash + 1));
                }
                c.params = pit == params.end() ? nullptr : &pit->second;
                c.role = GuessTextureRole(file.path, c.params, image.kind);
                c.file = c.key + ".ntex";
                if (EnhanceTexture(image, c.role, options.enhance))
                    ++enhanced;

                const Bytes ntex = WriteNtex(image, c.role);
                const fs::path out = outRoot / PathFromUtf8(c.file);
                fs::create_directories(out.parent_path());
                std::ofstream f(out, std::ios::binary);
                f.write(reinterpret_cast<const char*>(ntex.data()), static_cast<std::streamsize>(ntex.size()));
                if (!f)
                    throw std::runtime_error("cannot write " + PathToUtf8(out));

                bytesIn += dds.size();
                bytesOut += ntex.size();
                image.data.clear();
                image.data.shrink_to_fit();
                c.info = std::move(image);
            }
            catch (const std::exception& e)
            {
                errors[i] = file.path + ": " + e.what();
            }
            const std::size_t n = ++done;
            if (options.progress)
            {
                std::lock_guard<std::mutex> lock(progressMutex);
                options.progress(n, work.size());
            }
        }
    };

    const unsigned threadCount = std::max(1u, options.threads ? options.threads : std::thread::hardware_concurrency());
    std::vector<std::thread> threads;
    for (unsigned t = 0; t < threadCount; ++t)
        threads.emplace_back(worker);
    for (auto& t : threads)
        t.join();

    // 3. Index.
    std::map<std::string, const Converted*> index;
    for (std::size_t i = 0; i < results.size(); ++i)
    {
        if (!errors[i].empty())
        {
            report.errors.push_back(errors[i]);
            ++report.failed;
            continue;
        }
        index[results[i].key] = &results[i];
        ++report.converted;
        ++report.sourceFormats[results[i].info.sourceFormat];
        ++report.roles[ToString(results[i].role)];
    }
    report.bytesIn = bytesIn;
    report.bytesOut = bytesOut;
    report.enhanced = enhanced;

    std::ostringstream json;
    const GameInstall& g = vfs.Install();
    json << "{\n  \"format\": \"noolith-textures\",\n  \"version\": " << kNtexVersion << ",\n  \"game\": \""
         << ToShortString(g.game) << "\",\n  \"edition\": \"" << (g.edition == Edition::Enhanced ? "enhanced" : "original")
         << "\",\n  \"textures\": {";
    bool first = true;
    for (const auto& [key, c] : index)
    {
        const TextureImage& im = c->info;
        json << (first ? "\n" : ",\n") << "    \"" << JsonEscape(ToUtf8(key)) << "\": {\"file\": \"" << JsonEscape(ToUtf8(c->file))
             << "\", \"format\": \"" << ToString(im.format) << "\", \"source\": \"" << im.sourceFormat << "\", \"kind\": \""
             << ToString(im.kind) << "\", \"width\": " << im.width << ", \"height\": " << im.height;
        if (im.kind == TextureKind::Volume)
            json << ", \"depth\": " << im.depth;
        json
             << ", \"mips\": " << im.mips.size() << ", \"role\": \"" << ToString(c->role) << "\", \"srgb\": "
             << (IsSrgbRole(c->role) ? "true" : "false") << ", \"alpha\": " << (im.hasAlpha ? "true" : "false");
        if (c->params)
        {
            const TextureParams& p = *c->params;
            if (!p.bumpName.empty())
                json << ", \"bump\": \"" << JsonEscape(ToUtf8(p.bumpName)) << "\"";
            if (!p.detailName.empty())
                json << ", \"detail\": \"" << JsonEscape(ToUtf8(p.detailName)) << "\", \"detailScale\": " << FormatFloat(p.detailScale);
            if (!p.detailUsage.empty())
                json << ", \"detailUsage\": \"" << p.detailUsage << "\"";
            if (p.material)
                json << ", \"material\": " << FormatFloat(*p.material);
        }
        json << "}";
        first = false;
    }
    json << "\n  }\n}\n";

    fs::create_directories(outRoot);
    std::ofstream(outRoot / "textures.json", std::ios::binary) << json.str();
    return report;
}
} // namespace noolith
