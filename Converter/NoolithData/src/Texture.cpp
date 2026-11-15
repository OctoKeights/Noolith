#include "NoolithData/Texture.h"

#include <algorithm>
#include <cctype>
#include <cstring>
#include <stdexcept>

namespace noolith
{
namespace
{
// ---- DDS constants ------------------------------------------------------------------------
constexpr std::uint32_t DDSD_MIPMAPCOUNT = 0x20000;
constexpr std::uint32_t DDPF_ALPHAPIXELS = 0x1;
constexpr std::uint32_t DDPF_ALPHA = 0x2;
constexpr std::uint32_t DDPF_FOURCC = 0x4;
constexpr std::uint32_t DDPF_RGB = 0x40;
constexpr std::uint32_t DDPF_LUMINANCE = 0x20000;
constexpr std::uint32_t DDSCAPS2_CUBEMAP = 0x200;
constexpr std::uint32_t DDSCAPS2_VOLUME = 0x200000;

constexpr std::uint32_t FourCC(char a, char b, char c, char d)
{
    return static_cast<std::uint32_t>(static_cast<std::uint8_t>(a)) |
        (static_cast<std::uint32_t>(static_cast<std::uint8_t>(b)) << 8) |
        (static_cast<std::uint32_t>(static_cast<std::uint8_t>(c)) << 16) |
        (static_cast<std::uint32_t>(static_cast<std::uint8_t>(d)) << 24);
}

std::uint32_t U32(const std::uint8_t* p)
{
    return static_cast<std::uint32_t>(p[0]) | (static_cast<std::uint32_t>(p[1]) << 8) |
        (static_cast<std::uint32_t>(p[2]) << 16) | (static_cast<std::uint32_t>(p[3]) << 24);
}

// Legacy uncompressed layouts we expand to BGRA8 (or pass through as G8).
enum class Legacy
{
    None,        // already a target format
    BGRX8,       // 32-bit, no alpha
    RGBA8Masks,  // 32-bit, R in low byte -> keep as RGBA8
    RGB8,        // 24-bit
    R5G6B5,
    A1R5G5B5,
    A4R4G4B4,
    L8,
    A8,
    A8L8,
};

std::uint32_t BytesPerPixelOfSource(Legacy legacy)
{
    switch (legacy)
    {
    case Legacy::RGB8: return 3;
    case Legacy::R5G6B5:
    case Legacy::A1R5G5B5:
    case Legacy::A4R4G4B4:
    case Legacy::A8L8: return 2;
    case Legacy::L8:
    case Legacy::A8: return 1;
    default: return 4;
    }
}

std::uint8_t Expand(std::uint32_t v, int bits) { return static_cast<std::uint8_t>((v * 255 + ((1u << bits) - 1) / 2) / ((1u << bits) - 1)); }

// Converts one level of a legacy layout into BGRA8 (dst has width*height*4 bytes).
void ExpandToBgra(Legacy legacy, const std::uint8_t* src, std::uint8_t* dst, std::size_t pixels)
{
    for (std::size_t i = 0; i < pixels; ++i)
    {
        std::uint8_t b = 0, g = 0, r = 0, a = 255;
        switch (legacy)
        {
        case Legacy::BGRX8: b = src[i * 4]; g = src[i * 4 + 1]; r = src[i * 4 + 2]; break;
        case Legacy::RGB8: b = src[i * 3]; g = src[i * 3 + 1]; r = src[i * 3 + 2]; break;
        case Legacy::R5G6B5:
        {
            const std::uint32_t v = src[i * 2] | (src[i * 2 + 1] << 8);
            r = Expand((v >> 11) & 31, 5); g = Expand((v >> 5) & 63, 6); b = Expand(v & 31, 5);
            break;
        }
        case Legacy::A1R5G5B5:
        {
            const std::uint32_t v = src[i * 2] | (src[i * 2 + 1] << 8);
            a = (v & 0x8000) ? 255 : 0; r = Expand((v >> 10) & 31, 5); g = Expand((v >> 5) & 31, 5); b = Expand(v & 31, 5);
            break;
        }
        case Legacy::A4R4G4B4:
        {
            const std::uint32_t v = src[i * 2] | (src[i * 2 + 1] << 8);
            a = Expand((v >> 12) & 15, 4); r = Expand((v >> 8) & 15, 4); g = Expand((v >> 4) & 15, 4); b = Expand(v & 15, 4);
            break;
        }
        case Legacy::A8: a = src[i]; r = g = b = 255; break;
        case Legacy::A8L8: r = g = b = src[i * 2]; a = src[i * 2 + 1]; break;
        default: break;
        }
        dst[i * 4] = b;
        dst[i * 4 + 1] = g;
        dst[i * 4 + 2] = r;
        dst[i * 4 + 3] = a;
    }
}


std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

bool EndsWith(const std::string& s, const std::string& suffix)
{
    return s.size() >= suffix.size() && s.compare(s.size() - suffix.size(), suffix.size(), suffix) == 0;
}
} // namespace

std::uint64_t MipDataSize(PixelFormat format, std::uint32_t width, std::uint32_t height)
{
    const std::uint64_t w = std::max<std::uint32_t>(1, width);
    const std::uint64_t h = std::max<std::uint32_t>(1, height);
    switch (format)
    {
    case PixelFormat::BC1:
    case PixelFormat::BC4: return ((w + 3) / 4) * ((h + 3) / 4) * 8;
    case PixelFormat::BC2:
    case PixelFormat::BC3:
    case PixelFormat::BC5:
    case PixelFormat::BC7: return ((w + 3) / 4) * ((h + 3) / 4) * 16;
    case PixelFormat::BGRA8:
    case PixelFormat::RGBA8: return w * h * 4;
    case PixelFormat::G8: return w * h;
    case PixelFormat::RGBA16F: return w * h * 8;
    default: return 0;
    }
}

TextureImage ReadDds(const Bytes& file)
{
    if (file.size() < 128 || U32(file.data()) != FourCC('D', 'D', 'S', ' '))
        throw std::runtime_error("not a DDS file");
    const std::uint8_t* h = file.data() + 4;
    if (U32(h) != 124)
        throw std::runtime_error("bad DDS header size");

    const std::uint32_t flags = U32(h + 4);
    TextureImage img;
    img.height = U32(h + 8);
    img.width = U32(h + 12);
    const std::uint32_t headerDepth = U32(h + 20);
    const std::uint32_t headerMips = U32(h + 24);
    const std::uint8_t* pf = h + 72;
    const std::uint32_t pfFlags = U32(pf + 4);
    const std::uint32_t fourCC = U32(pf + 8);
    const std::uint32_t bits = U32(pf + 12);
    const std::uint32_t rMask = U32(pf + 16), gMask = U32(pf + 20), bMask = U32(pf + 24), aMask = U32(pf + 28);
    const std::uint32_t caps2 = U32(h + 108);
    std::size_t dataOffset = 128;

    if (img.width == 0 || img.height == 0 || img.width > 16384 || img.height > 16384)
        throw std::runtime_error("bad DDS dimensions");

    if (caps2 & DDSCAPS2_CUBEMAP)
    {
        img.kind = TextureKind::Cube;
        img.faces = 6;
    }
    else if ((caps2 & DDSCAPS2_VOLUME) && headerDepth > 1)
    {
        img.kind = TextureKind::Volume;
        img.depth = headerDepth;
    }

    Legacy legacy = Legacy::None;
    if (pfFlags & DDPF_FOURCC)
    {
        switch (fourCC)
        {
        case FourCC('D', 'X', 'T', '1'): img.format = PixelFormat::BC1; img.sourceFormat = "DXT1"; break;
        case FourCC('D', 'X', 'T', '2'):
        case FourCC('D', 'X', 'T', '3'): img.format = PixelFormat::BC2; img.sourceFormat = "DXT3"; img.hasAlpha = true; break;
        case FourCC('D', 'X', 'T', '4'):
        case FourCC('D', 'X', 'T', '5'): img.format = PixelFormat::BC3; img.sourceFormat = "DXT5"; img.hasAlpha = true; break;
        case FourCC('A', 'T', 'I', '1'):
        case FourCC('B', 'C', '4', 'U'): img.format = PixelFormat::BC4; img.sourceFormat = "BC4"; break;
        case FourCC('A', 'T', 'I', '2'):
        case FourCC('B', 'C', '5', 'U'): img.format = PixelFormat::BC5; img.sourceFormat = "BC5"; break;
        case 113: img.format = PixelFormat::RGBA16F; img.sourceFormat = "A16B16G16R16F"; img.hasAlpha = true; break;
        case FourCC('D', 'X', '1', '0'):
        {
            if (file.size() < 148)
                throw std::runtime_error("truncated DX10 header");
            const std::uint8_t* dx10 = file.data() + 128;
            const std::uint32_t dxgi = U32(dx10);
            const std::uint32_t miscFlag = U32(dx10 + 8);
            const std::uint32_t arraySize = U32(dx10 + 12);
            dataOffset = 148;
            if (miscFlag & 0x4) // D3D11_RESOURCE_MISC_TEXTURECUBE
            {
                img.kind = TextureKind::Cube;
                img.faces = 6;
            }
            if (arraySize > 1 && img.kind != TextureKind::Cube)
                throw std::runtime_error("texture arrays are not supported");
            switch (dxgi)
            {
            case 71: case 72: img.format = PixelFormat::BC1; break;
            case 74: case 75: img.format = PixelFormat::BC2; img.hasAlpha = true; break;
            case 77: case 78: img.format = PixelFormat::BC3; img.hasAlpha = true; break;
            case 80: case 81: img.format = PixelFormat::BC4; break;
            case 83: case 84: img.format = PixelFormat::BC5; break;
            case 98: case 99: img.format = PixelFormat::BC7; img.hasAlpha = true; break;
            case 28: case 29: img.format = PixelFormat::RGBA8; img.hasAlpha = true; break;
            case 87: case 91: img.format = PixelFormat::BGRA8; img.hasAlpha = true; break;
            case 61: img.format = PixelFormat::G8; break;
            case 10: img.format = PixelFormat::RGBA16F; img.hasAlpha = true; break;
            default: throw std::runtime_error("unsupported DXGI format " + std::to_string(dxgi));
            }
            img.sourceFormat = "DXGI_" + std::to_string(dxgi);
            break;
        }
        default:
        {
            char cc[5] = {static_cast<char>(fourCC & 0xFF), static_cast<char>((fourCC >> 8) & 0xFF),
                static_cast<char>((fourCC >> 16) & 0xFF), static_cast<char>((fourCC >> 24) & 0xFF), 0};
            throw std::runtime_error(std::string("unsupported FourCC ") + (fourCC < 256 ? std::to_string(fourCC) : cc));
        }
        }
    }
    else if (bits == 32 && rMask == 0x00FF0000 && gMask == 0x0000FF00 && bMask == 0x000000FF)
    {
        const bool alpha = (pfFlags & DDPF_ALPHAPIXELS) && aMask == 0xFF000000u;
        img.format = PixelFormat::BGRA8;
        img.hasAlpha = alpha;
        img.sourceFormat = alpha ? "A8R8G8B8" : "X8R8G8B8";
        legacy = alpha ? Legacy::None : Legacy::BGRX8;
    }
    else if (bits == 32 && rMask == 0x000000FF && gMask == 0x0000FF00 && bMask == 0x00FF0000)
    {
        img.format = PixelFormat::RGBA8;
        img.hasAlpha = (pfFlags & DDPF_ALPHAPIXELS) != 0;
        img.sourceFormat = "A8B8G8R8";
        legacy = Legacy::RGBA8Masks;
    }
    else if ((pfFlags & DDPF_RGB) && bits == 24)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "R8G8B8"; legacy = Legacy::RGB8;
    }
    else if ((pfFlags & DDPF_RGB) && bits == 16 && rMask == 0xF800)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "R5G6B5"; legacy = Legacy::R5G6B5;
    }
    else if ((pfFlags & DDPF_RGB) && bits == 16 && rMask == 0x7C00)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "A1R5G5B5"; legacy = Legacy::A1R5G5B5; img.hasAlpha = true;
    }
    else if ((pfFlags & DDPF_RGB) && bits == 16 && rMask == 0x0F00)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "A4R4G4B4"; legacy = Legacy::A4R4G4B4; img.hasAlpha = true;
    }
    else if ((pfFlags & DDPF_LUMINANCE) && bits == 16)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "A8L8"; legacy = Legacy::A8L8; img.hasAlpha = true;
    }
    else if ((pfFlags & DDPF_LUMINANCE) && bits == 8)
    {
        img.format = PixelFormat::G8; img.sourceFormat = "L8"; legacy = Legacy::L8;
    }
    else if ((pfFlags & DDPF_ALPHA) && bits == 8)
    {
        img.format = PixelFormat::BGRA8; img.sourceFormat = "A8"; legacy = Legacy::A8; img.hasAlpha = true;
    }
    else
    {
        throw std::runtime_error("unsupported uncompressed DDS layout (" + std::to_string(bits) + " bpp)");
    }

    // Mip chain. Also cap at the full chain length for the largest dimension.
    std::uint32_t mipCount = (flags & DDSD_MIPMAPCOUNT) && headerMips > 0 ? headerMips : 1;
    std::uint32_t fullChain = 1;
    for (std::uint32_t d = std::max({img.width, img.height, img.depth}); d > 1; d >>= 1)
        ++fullChain;
    mipCount = std::min(mipCount, fullChain);

    // DDS stores cube maps face-major (all mips of face 0, then face 1, ...). Noolith stores
    // mip-major, so gather per-mip offsets first.
    struct Level
    {
        std::uint32_t w, h, d;
        std::uint64_t sourceSize;  // one face, in the source layout
        std::uint64_t targetSize;  // one face, in the target format
    };
    std::vector<Level> levels;
    // (L8 stays one byte a pixel, as G8: only the layouts that become BGRA8 are expanded.)
    const bool expand = legacy != Legacy::None && legacy != Legacy::RGBA8Masks && legacy != Legacy::L8;
    std::uint64_t perFace = 0;
    for (std::uint32_t m = 0; m < mipCount; ++m)
    {
        Level l;
        l.w = std::max<std::uint32_t>(1, img.width >> m);
        l.h = std::max<std::uint32_t>(1, img.height >> m);
        l.d = img.kind == TextureKind::Volume ? std::max<std::uint32_t>(1, img.depth >> m) : 1;
        l.targetSize = MipDataSize(img.format, l.w, l.h) * l.d;
        l.sourceSize = expand ? static_cast<std::uint64_t>(l.w) * l.h * l.d * BytesPerPixelOfSource(legacy) : l.targetSize;
        if (dataOffset + (perFace + l.sourceSize) * img.faces > file.size())
            break; // truncated chain: keep the complete mips
        perFace += l.sourceSize;
        levels.push_back(l);
    }
    if (levels.empty())
        throw std::runtime_error("DDS has no complete mip level");

    std::uint64_t total = 0;
    for (const Level& l : levels)
        total += l.targetSize * img.faces;
    img.data.resize(static_cast<std::size_t>(total));

    std::uint64_t out = 0;
    std::uint64_t mipSourceOffset = 0;
    for (const Level& l : levels)
    {
        NtexMip mip;
        mip.width = l.w;
        mip.height = l.h;
        mip.depth = l.d;
        mip.dataSize = l.targetSize * img.faces;
        img.mips.push_back(mip);

        for (std::uint32_t face = 0; face < img.faces; ++face)
        {
            const std::uint8_t* src = file.data() + dataOffset + face * perFace + mipSourceOffset;
            std::uint8_t* dst = img.data.data() + out;
            if (expand)
                ExpandToBgra(legacy, src, dst, static_cast<std::size_t>(l.w) * l.h * l.d);
            else
                std::memcpy(dst, src, static_cast<std::size_t>(l.targetSize));
            out += l.targetSize;
        }
        mipSourceOffset += l.sourceSize;
    }
    return img;
}

std::optional<TextureParams> ReadThm(const Bytes& file)
{
    // Chunked: {u32 id, u32 size, data}. See OpenXRay Layers/xrRender/ETextureParams.cpp.
    constexpr std::uint32_t kParams = 0x0812, kType = 0x0814, kDetail = 0x0815, kMaterial = 0x0816, kBump = 0x0817;
    TextureParams params;
    bool sawParams = false;
    std::size_t o = 0;
    auto readString = [&](const std::uint8_t* p, std::size_t max, std::size_t& used) {
        std::size_t n = 0;
        while (n < max && p[n] != 0)
            ++n;
        used = std::min(n + 1, max);
        return std::string(reinterpret_cast<const char*>(p), n);
    };
    while (o + 8 <= file.size())
    {
        const std::uint32_t id = U32(&file[o]) & 0x7FFFFFFFu;
        const std::uint32_t size = U32(&file[o + 4]);
        if (o + 8 + size > file.size())
            return std::nullopt;
        const std::uint8_t* p = &file[o + 8];
        std::size_t used = 0;
        float f = 0;
        switch (id)
        {
        case kParams: sawParams = size >= 32; break;
        case kType:
            if (size >= 4)
                params.thmType = U32(p);
            break;
        case kDetail:
            params.detailName = readString(p, size, used);
            if (size >= used + 4)
            {
                std::memcpy(&f, p + used, 4);
                params.detailScale = f;
            }
            break;
        case kMaterial:
            if (size >= 8)
            {
                std::memcpy(&f, p + 4, 4);
                params.material = static_cast<float>(U32(p)) + f;
            }
            break;
        case kBump:
            // float virtual height, u32 mode (2 = use, 3 = use parallax), name
            if (size >= 8 && (U32(p + 4) == 2 || U32(p + 4) == 3))
                params.bumpName = readString(p + 8, size - 8, used);
            break;
        default: break;
        }
        o += 8 + size;
    }
    if (!sawParams)
        return std::nullopt;
    return params;
}

TextureRole GuessTextureRole(const std::string& gamePathIn, const TextureParams* params, TextureKind kind)
{
    std::string p = ToLower(gamePathIn);
    std::replace(p.begin(), p.end(), '/', '\\');
    const auto dot = p.rfind('.');
    if (dot != std::string::npos && p.find('\\', dot) == std::string::npos)
        p.erase(dot);
    const std::string file = p.substr(p.rfind('\\') + 1);

    if (EndsWith(p, "_bump#"))
        return TextureRole::BumpError;
    if (EndsWith(p, "_bump") || (params && params->thmType && *params->thmType == 2))
        return TextureRole::Bump;
    if ((params && params->thmType && *params->thmType == 3) || file.find("normal") != std::string::npos ||
        file.find("_nmap") != std::string::npos || file.find("bump") != std::string::npos)
        return TextureRole::Normal;
    if (p.rfind("levels\\", 0) == 0 && file.rfind("lmap#", 0) == 0)
        return TextureRole::Lightmap;
    if (kind == TextureKind::Cube || p.rfind("textures\\sky\\", 0) == 0)
        return TextureRole::Sky;
    if (p.rfind("textures\\ui\\", 0) == 0 || p.rfind("textures\\intro\\", 0) == 0)
        return TextureRole::Ui;
    if (p.rfind("textures\\detail\\", 0) == 0)
        return TextureRole::Detail;
    if (EndsWith(p, "_mask") || EndsWith(p, "_lm"))
        return TextureRole::Mask;
    return TextureRole::Diffuse;
}

bool IsSrgbRole(TextureRole role)
{
    return role == TextureRole::Diffuse || role == TextureRole::Detail || role == TextureRole::Sky || role == TextureRole::Ui;
}

Bytes WriteNtex(const TextureImage& image, TextureRole role)
{
    NtexHeader header;
    header.format = image.format;
    header.kind = image.kind;
    header.width = image.width;
    header.height = image.height;
    header.depth = image.depth;
    header.faces = image.faces;
    header.mipCount = static_cast<std::uint32_t>(image.mips.size());
    header.flags = (IsSrgbRole(role) ? NtexFlagSrgb : 0u) | (image.hasAlpha ? NtexFlagHasAlpha : 0u);
    header.role = role;

    Bytes out(sizeof(NtexHeader) + image.mips.size() * sizeof(NtexMip) + image.data.size());
    std::uint8_t* p = out.data();
    std::memcpy(p, &header, sizeof header);
    p += sizeof header;
    for (const NtexMip& mip : image.mips)
    {
        std::memcpy(p, &mip, sizeof mip);
        p += sizeof mip;
    }
    if (!image.data.empty())
        std::memcpy(p, image.data.data(), image.data.size());
    return out;
}

const char* ToString(PixelFormat format)
{
    switch (format)
    {
    case PixelFormat::BC1: return "BC1";
    case PixelFormat::BC2: return "BC2";
    case PixelFormat::BC3: return "BC3";
    case PixelFormat::BC4: return "BC4";
    case PixelFormat::BC5: return "BC5";
    case PixelFormat::BC7: return "BC7";
    case PixelFormat::BGRA8: return "BGRA8";
    case PixelFormat::RGBA8: return "RGBA8";
    case PixelFormat::G8: return "G8";
    case PixelFormat::RGBA16F: return "RGBA16F";
    default: return "unknown";
    }
}

const char* ToString(TextureKind kind)
{
    switch (kind)
    {
    case TextureKind::Texture2D: return "2d";
    case TextureKind::Cube: return "cube";
    case TextureKind::Volume: return "volume";
    }
    return "?";
}

const char* ToString(TextureRole role)
{
    switch (role)
    {
    case TextureRole::Diffuse: return "diffuse";
    case TextureRole::Bump: return "bump";
    case TextureRole::BumpError: return "bump_error";
    case TextureRole::Lightmap: return "lightmap";
    case TextureRole::Mask: return "mask";
    case TextureRole::Detail: return "detail";
    case TextureRole::Sky: return "sky";
    case TextureRole::Ui: return "ui";
    case TextureRole::Normal: return "normal";
    }
    return "?";
}
} // namespace noolith
