#pragma once

// Optional quality pass applied while converting textures:
//  - 2x upscale (bicubic, wrapping, since most game textures tile),
//  - a subtle unsharp mask and a slight contrast lift on colour textures,
//  - a fresh mip chain, re-encoded to the source's block format.
// Normal/bump maps are only upscaled (sharpening or contrast would bend the normals). Cube maps,
// volumes, lightmaps, UI and mask textures are left as they are.

#include "NoolithData/Export.h"
#include "NoolithData/Texture.h"

#include <string>

namespace noolith
{
struct TextureEnhanceOptions
{
    bool enabled = true;
    std::uint32_t scale = 2;        // integer upscale factor (1 = no upscale)
    float sharpen = 0.5f;           // unsharp mask amount on colour textures (0 = off)
    float contrast = 1.05f;         // contrast around mid grey on colour textures (1 = off)
    std::uint32_t maxSize = 4096;   // don't upscale beyond this width/height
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
