#pragma once

// Optional quality pass applied while converting textures:
//  - 2x upscale (bicubic, wrapping, since most game textures tile),
//  - a subtle unsharp mask and a slight contrast lift on colour textures,
//  - a fresh mip chain, re-encoded to the source's block format.
// Normal/bump maps are only upscaled (sharpening or contrast would bend the normals). Cube maps,
// volumes, lightmaps, UI and mask textures are left as they are.

#include "NoolithData/Export.h"
#include "NoolithData/Texture.h"

#include <functional>
#include <string>

namespace noolith
{
// The enhance pass on a graphics card (supplied by the Unreal side; the CLI has none). The callback
// gets the decoded top mip and returns the finished, block-compressed mip chain.
struct GpuTextureJob
{
    std::uint32_t width = 0, height = 0;   // source size
    std::vector<std::uint8_t> rgba;        // source pixels, RGBA8 as stored (sRGB stays sRGB)
    std::uint32_t scale = 2;               // integer upscale
    bool colour = true;                    // apply sharpen and contrast (colour textures only)
    float sharpen = 0.5f, contrast = 1.05f;
    PixelFormat format = PixelFormat::BC3; // BC1, BC3, BC4 or BC5
    std::uint32_t mipCount = 1;            // mips to produce, from the upscaled top down
};
struct GpuTextureResult
{
    std::uint32_t width = 0, height = 0;   // top mip size
    std::vector<NtexMip> mips;
    Bytes data;                            // mip-major blocks, as in .ntex
};
using GpuTextureFn = std::function<bool(const GpuTextureJob& job, GpuTextureResult& result)>;

struct TextureEnhanceOptions
{
    bool enabled = true;
    std::uint32_t scale = 2;        // integer upscale factor (1 = no upscale)
    float sharpen = 0.5f;           // unsharp mask amount on colour textures (0 = off)
    float contrast = 1.05f;         // contrast around mid grey on colour textures (1 = off)
    std::uint32_t maxSize = 4096;   // don't upscale beyond this width/height
    GpuTextureFn gpu;               // if set, used for BC1/BC3/BC4/BC5 textures (BC7 and others: CPU)
};

// Returns true if the image was changed. Throws std::runtime_error on undecodable data.
bool EnhanceTexture(TextureImage& image, TextureRole role, const TextureEnhanceOptions& options);

// The top mip of a 2D .ntex texture as 8-bit BGRA (for importing it into the editor as an asset).
struct DecodedTexture
{
    std::uint32_t width = 0, height = 0;
    std::vector<std::uint8_t> bgra; // width * height * 4
    TextureRole role = TextureRole::Diffuse;
    bool srgb = true;
    bool hasAlpha = false;
};

// Returns false (and the reason) for cube maps, volumes and undecodable data.
NOOLITH_DATA_API bool DecodeNtex(const Bytes& ntex, DecodedTexture& out, std::string* error = nullptr);
} // namespace noolith
