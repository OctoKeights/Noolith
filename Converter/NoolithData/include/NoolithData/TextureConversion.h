#pragma once

// Converts every texture of an install into Noolith .ntex files plus a textures.json index.
//
// Output layout (forward slashes, lower case, extension replaced):
//   <out>/textures/wood/wood_board1.ntex
//   <out>/levels/zaton/lmap#1_1.ntex
//   <out>/textures.json        one entry per texture, keyed by game path without extension
//                              (e.g. "textures/wood/wood_board1"), with format, role and the
//                              bump/detail/material parameters from .thm files and textures.ltx.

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
struct TextureConversionOptions
{
    std::string pattern = "*.dds";  // which game files to convert (wildcards)
    TextureEnhanceOptions enhance;  // 2x upscale + subtle sharpen/contrast (see TextureEnhance.h)
    unsigned threads = 0;           // 0 = hardware concurrency
    std::function<void(std::size_t done, std::size_t total)> progress;
};

struct TextureConversionReport
{
    std::size_t converted = 0;
    std::size_t failed = 0;
    std::uint64_t bytesIn = 0;
    std::uint64_t bytesOut = 0;
    std::size_t paramsFromThm = 0;
    std::size_t paramsFromLtx = 0;
    std::map<std::string, std::size_t> sourceFormats;   // "DXT5" -> count
    std::map<std::string, std::size_t> roles;           // "diffuse" -> count
    std::size_t enhanced = 0;                            // textures upscaled/sharpened
    std::vector<std::string> errors;                    // "path: reason"
};

TextureConversionReport ConvertTextures(const VirtualFileSystem& vfs, const std::filesystem::path& outRoot,
    const TextureConversionOptions& options = {});

// "textures\wood\wood_board1.dds" -> "textures/wood/wood_board1"
std::string TextureKey(const std::string& gamePath);
} // namespace noolith
