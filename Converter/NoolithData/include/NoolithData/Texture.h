#pragma once

// Textures: reading X-Ray DDS/THM data and writing Noolith texture files (.ntex).
//
// .ntex layout (little-endian). The Unreal loader (Source/Noolith/NoolithTextureLoader.cpp)
// reads the same layout; keep the two in sync and bump kNtexVersion on any change.
//
//   NtexHeader                                     64 bytes
//   NtexMip[mipCount]                              24 bytes each
//   pixel data, mip-major: for each mip, every face (cube) or slice (volume) back to back,
//   rows tightly packed (BC formats: rows of 4x4 blocks).

#include "NoolithData/Compression.h"

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace noolith
{
constexpr std::uint32_t kNtexMagic = 0x5845544E; // "NTEX"
constexpr std::uint32_t kNtexVersion = 1;

enum class PixelFormat : std::uint32_t
{
    Unknown = 0,
    BC1 = 1,    // DXT1
    BC2 = 2,    // DXT3
    BC3 = 3,    // DXT5
    BC4 = 4,
    BC5 = 5,
    BC7 = 6,
    BGRA8 = 7,
    RGBA8 = 8,
    G8 = 9,
    RGBA16F = 10,
};

enum class TextureKind : std::uint32_t
{
    Texture2D = 0,
    Cube = 1,
    Volume = 2,
};

// How the texture is used. Decides sRGB and, later, how materials consume it.
enum class TextureRole : std::uint32_t
{
    Diffuse = 0,     // colour (sRGB)
    Bump = 1,        // X-Ray *_bump: packed normal + specular (linear)
    BumpError = 2,   // X-Ray *_bump#: normal error correction + height (linear)
    Lightmap = 3,    // levels\*\lmap#N_1 / _2 (linear)
    Mask = 4,        // terrain masks and other data textures (linear)
    Detail = 5,      // detail textures (sRGB)
    Sky = 6,         // sky cube maps (sRGB)
    Ui = 7,          // interface (sRGB)
    Normal = 8,      // standard tangent-space normal maps, e.g. water (linear)
};

enum NtexFlags : std::uint32_t
{
    NtexFlagSrgb = 1u << 0,
    NtexFlagHasAlpha = 1u << 1,
};

#pragma pack(push, 1)
struct NtexHeader
{
    std::uint32_t magic = kNtexMagic;
    std::uint32_t version = kNtexVersion;
    PixelFormat format = PixelFormat::Unknown;
    TextureKind kind = TextureKind::Texture2D;
    std::uint32_t width = 0;
    std::uint32_t height = 0;
    std::uint32_t depth = 1;      // volume slices; 1 otherwise
    std::uint32_t faces = 1;      // 6 for cube maps; 1 otherwise
    std::uint32_t mipCount = 0;
    std::uint32_t flags = 0;      // NtexFlags
    TextureRole role = TextureRole::Diffuse;
    std::uint32_t reserved[5] = {};
};

struct NtexMip
{
    std::uint32_t width = 0;
    std::uint32_t height = 0;
    std::uint32_t depth = 1;
    std::uint32_t reserved = 0;
    std::uint64_t dataSize = 0;   // bytes for this mip, all faces/slices
};
#pragma pack(pop)

static_assert(sizeof(NtexHeader) == 64, "NtexHeader layout");
static_assert(sizeof(NtexMip) == 24, "NtexMip layout");

// A decoded image, ready to write as .ntex.
struct TextureImage
{
    PixelFormat format = PixelFormat::Unknown;
    TextureKind kind = TextureKind::Texture2D;
    std::uint32_t width = 0;
    std::uint32_t height = 0;
    std::uint32_t depth = 1;
    std::uint32_t faces = 1;
    std::vector<NtexMip> mips;
    Bytes data;                   // mip-major, as in the file
    bool hasAlpha = false;
    std::string sourceFormat;     // e.g. "DXT5", "A8R8G8B8", for reports
};

// Parses a DDS file. Uncompressed legacy formats (24-bit, 16-bit, L8, A8, A8L8) are expanded to
// BGRA8. Truncated mip chains are cut at the last complete mip. Throws std::runtime_error.
TextureImage ReadDds(const Bytes& file);

// Texture parameters from .thm files and textures\textures.ltx.
struct TextureParams
{
    std::optional<std::uint32_t> thmType;   // STextureParams::ETType (0 image, 1 cube, 2 bump, 3 normal, 4 terrain)
    std::string bumpName;                   // e.g. "wood\wood_board1_bump"
    std::string detailName;
    float detailScale = 0.0f;
    std::string detailUsage;                // "diffuse", "bump", "diffuse_or_bump"
    std::optional<float> material;          // X-Ray material index + weight
};

// Parses a binary .thm file. Returns nothing if it isn't one.
std::optional<TextureParams> ReadThm(const Bytes& file);

// Byte size of one mip level of one face/slice.
std::uint64_t MipDataSize(PixelFormat format, std::uint32_t width, std::uint32_t height);

// Decides the role from the texture's game path (e.g. "textures\wood\wood_board1_bump") and THM type.
TextureRole GuessTextureRole(const std::string& gamePath, const TextureParams* params, TextureKind kind);

// sRGB decoding applies to colour roles only.
bool IsSrgbRole(TextureRole role);

Bytes WriteNtex(const TextureImage& image, TextureRole role);

const char* ToString(PixelFormat format);
const char* ToString(TextureKind kind);
const char* ToString(TextureRole role);
} // namespace noolith
