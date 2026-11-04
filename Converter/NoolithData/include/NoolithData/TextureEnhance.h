#pragma once

// Optional quality pass applied while converting textures:
//  - 2x upscale (bicubic, wrapping, since most game textures tile),
//  - a subtle unsharp mask and a slight contrast lift on colour textures,
//  - a fresh mip chain, re-encoded to the source's block format.
// Normal/bump maps are only upscaled (sharpening or contrast would bend the normals). Cube maps,
// volumes, lightmaps, UI and mask textures are left as they are.

#include "NoolithData/Texture.h"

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
} // namespace noolith
