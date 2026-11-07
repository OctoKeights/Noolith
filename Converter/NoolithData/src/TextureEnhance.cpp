#include "NoolithData/TextureEnhance.h"

#include "../third_party/bc7enc_rdo/bc7decomp.h"
#include "../third_party/bc7enc_rdo/bc7enc.h"
#include "../third_party/bc7enc_rdo/rgbcx.h"

#include <algorithm>
#include <cmath>
#include <condition_variable>
#include <cstring>
#include <mutex>
#include <stdexcept>

namespace noolith
{
namespace
{
struct Rgba
{
    std::uint32_t width = 0, height = 0;
    std::vector<float> px; // 4 floats per pixel, 0..1, in the texture's stored space (sRGB stays sRGB)

    float* at(std::uint32_t x, std::uint32_t y) { return &px[(static_cast<std::size_t>(y) * width + x) * 4]; }
    const float* at(std::uint32_t x, std::uint32_t y) const { return &px[(static_cast<std::size_t>(y) * width + x) * 4]; }
};

void InitEncoders()
{
    static std::once_flag once;
    std::call_once(once, [] {
        rgbcx::init();
        bc7enc_compress_block_init();
    });
}

bool IsBlock(PixelFormat f)
{
    return f == PixelFormat::BC1 || f == PixelFormat::BC2 || f == PixelFormat::BC3 || f == PixelFormat::BC4 ||
        f == PixelFormat::BC5 || f == PixelFormat::BC7;
}

std::uint32_t BlockBytes(PixelFormat f)
{
    return (f == PixelFormat::BC1 || f == PixelFormat::BC4) ? 8 : 16;
}

// BC2 (DXT3): explicit 4-bit alpha + BC1 colour.
void UnpackBc2(const std::uint8_t* block, std::uint8_t* out)
{
    rgbcx::unpack_bc1(block + 8, out, true);
    for (int i = 0; i < 16; ++i)
    {
        const std::uint8_t a = (block[i / 2] >> ((i & 1) * 4)) & 0xF;
        out[i * 4 + 3] = static_cast<std::uint8_t>(a * 17);
    }
}

// Decodes mip 0 of a 2D texture to RGBA floats.
Rgba Decode(const TextureImage& image)
{
    Rgba img;
    img.width = image.width;
    img.height = image.height;
    // Checked before allocating: the size comes from the file for a decoded .ntex.
    const std::uint64_t available = image.mips.empty() ? 0 : image.mips[0].dataSize;
    if (image.width == 0 || image.height == 0 || available > image.data.size() ||
        available < MipDataSize(image.format, image.width, image.height))
        throw std::runtime_error("enhance: truncated mip 0");
    img.px.assign(static_cast<std::size_t>(img.width) * img.height * 4, 1.0f);
    const std::uint8_t* src = image.data.data();

    if (IsBlock(image.format))
    {
        const std::uint32_t bw = (img.width + 3) / 4, bh = (img.height + 3) / 4, bytes = BlockBytes(image.format);
        std::uint8_t block[16 * 4];
        for (std::uint32_t by = 0; by < bh; ++by)
            for (std::uint32_t bx = 0; bx < bw; ++bx)
            {
                const std::uint8_t* b = src + (static_cast<std::size_t>(by) * bw + bx) * bytes;
                std::fill(block, block + sizeof block, std::uint8_t(255));
                switch (image.format)
                {
                case PixelFormat::BC1: rgbcx::unpack_bc1(b, block, true); break;
                case PixelFormat::BC2: UnpackBc2(b, block); break;
                case PixelFormat::BC3: rgbcx::unpack_bc3(b, block); break;
                case PixelFormat::BC4: rgbcx::unpack_bc4(b, block, 4); break;
                case PixelFormat::BC5: rgbcx::unpack_bc5(b, block, 0, 1, 4); break;
                case PixelFormat::BC7: bc7decomp::unpack_bc7(b, reinterpret_cast<bc7decomp::color_rgba*>(block)); break;
                default: break;
                }
                for (int py = 0; py < 4; ++py)
                    for (int pxl = 0; pxl < 4; ++pxl)
                    {
                        const std::uint32_t x = bx * 4 + pxl, y = by * 4 + py;
                        if (x >= img.width || y >= img.height)
                            continue;
                        float* d = img.at(x, y);
                        for (int c = 0; c < 4; ++c)
                            d[c] = block[(py * 4 + pxl) * 4 + c] / 255.0f;
                    }
            }
        return img;
    }

    for (std::uint32_t y = 0; y < img.height; ++y)
        for (std::uint32_t x = 0; x < img.width; ++x)
        {
            const std::size_t i = static_cast<std::size_t>(y) * img.width + x;
            float* d = img.at(x, y);
            switch (image.format)
            {
            case PixelFormat::BGRA8:
                d[0] = src[i * 4 + 2] / 255.0f; d[1] = src[i * 4 + 1] / 255.0f; d[2] = src[i * 4 + 0] / 255.0f; d[3] = src[i * 4 + 3] / 255.0f;
                break;
            case PixelFormat::RGBA8:
                for (int c = 0; c < 4; ++c)
                    d[c] = src[i * 4 + c] / 255.0f;
                break;
            case PixelFormat::G8:
                d[0] = d[1] = d[2] = src[i] / 255.0f;
                break;
            default:
                throw std::runtime_error("enhance: unsupported format");
            }
        }
    return img;
}

// Catmull-Rom cubic weights.
void CubicWeights(float t, float w[4])
{
    const float t2 = t * t, t3 = t2 * t;
    w[0] = -0.5f * t3 + t2 - 0.5f * t;
    w[1] = 1.5f * t3 - 2.5f * t2 + 1.0f;
    w[2] = -1.5f * t3 + 2.0f * t2 + 0.5f * t;
    w[3] = 0.5f * t3 - 0.5f * t2;
}

Rgba Upscale(const Rgba& in, std::uint32_t scale)
{
    Rgba out;
    out.width = in.width * scale;
    out.height = in.height * scale;
    out.px.resize(static_cast<std::size_t>(out.width) * out.height * 4);
    auto wrap = [](int v, int n) { return ((v % n) + n) % n; };
    for (std::uint32_t y = 0; y < out.height; ++y)
    {
        const float sy = (y + 0.5f) / scale - 0.5f;
        const int iy = static_cast<int>(std::floor(sy));
        float wy[4];
        CubicWeights(sy - iy, wy);
        for (std::uint32_t x = 0; x < out.width; ++x)
        {
            const float sx = (x + 0.5f) / scale - 0.5f;
            const int ix = static_cast<int>(std::floor(sx));
            float wx[4];
            CubicWeights(sx - ix, wx);
            float acc[4] = {0, 0, 0, 0};
            for (int j = 0; j < 4; ++j)
            {
                const int yy = wrap(iy - 1 + j, static_cast<int>(in.height));
                for (int i = 0; i < 4; ++i)
                {
                    const float w = wx[i] * wy[j];
                    const float* s = in.at(static_cast<std::uint32_t>(wrap(ix - 1 + i, static_cast<int>(in.width))), static_cast<std::uint32_t>(yy));
                    for (int c = 0; c < 4; ++c)
                        acc[c] += w * s[c];
                }
            }
            float* d = out.at(x, y);
            for (int c = 0; c < 4; ++c)
                d[c] = std::clamp(acc[c], 0.0f, 1.0f);
        }
    }
    return out;
}

// Unsharp mask (3x3 Gaussian) and contrast around 0.5, on RGB only.
void SharpenAndContrast(Rgba& img, float amount, float contrast)
{
    if (amount <= 0.0f && contrast == 1.0f)
        return;
    const Rgba src = img;
    const float k[3] = {0.25f, 0.5f, 0.25f};
    for (std::uint32_t y = 0; y < img.height; ++y)
        for (std::uint32_t x = 0; x < img.width; ++x)
        {
            float blur[3] = {0, 0, 0};
            for (int j = -1; j <= 1; ++j)
                for (int i = -1; i <= 1; ++i)
                {
                    const std::uint32_t xx = (x + img.width + i) % img.width, yy = (y + img.height + j) % img.height;
                    const float* s = src.at(xx, yy);
                    const float w = k[i + 1] * k[j + 1];
                    for (int c = 0; c < 3; ++c)
                        blur[c] += w * s[c];
                }
            float* d = img.at(x, y);
            const float* s = src.at(x, y);
            for (int c = 0; c < 3; ++c)
            {
                float v = s[c] + amount * (s[c] - blur[c]);
                v = 0.5f + (v - 0.5f) * contrast;
                d[c] = std::clamp(v, 0.0f, 1.0f);
            }
        }
}

Rgba Downsample(const Rgba& in)
{
    Rgba out;
    out.width = std::max(1u, in.width / 2);
    out.height = std::max(1u, in.height / 2);
    out.px.resize(static_cast<std::size_t>(out.width) * out.height * 4);
    for (std::uint32_t y = 0; y < out.height; ++y)
        for (std::uint32_t x = 0; x < out.width; ++x)
        {
            float acc[4] = {0, 0, 0, 0};
            int n = 0;
            for (std::uint32_t j = 0; j < 2; ++j)
                for (std::uint32_t i = 0; i < 2; ++i)
                {
                    const std::uint32_t xx = std::min(in.width - 1, x * 2 + i), yy = std::min(in.height - 1, y * 2 + j);
                    const float* s = in.at(xx, yy);
                    for (int c = 0; c < 4; ++c)
                        acc[c] += s[c];
                    ++n;
                }
            float* d = out.at(x, y);
            for (int c = 0; c < 4; ++c)
                d[c] = acc[c] / n;
        }
    return out;
}

std::uint8_t ToByte(float v)
{
    return static_cast<std::uint8_t>(std::lround(std::clamp(v, 0.0f, 1.0f) * 255.0f));
}

void Encode(const Rgba& img, PixelFormat format, Bytes& out)
{
    if (!IsBlock(format))
    {
        for (std::uint32_t y = 0; y < img.height; ++y)
            for (std::uint32_t x = 0; x < img.width; ++x)
            {
                const float* s = img.at(x, y);
                switch (format)
                {
                case PixelFormat::BGRA8: out.push_back(ToByte(s[2])); out.push_back(ToByte(s[1])); out.push_back(ToByte(s[0])); out.push_back(ToByte(s[3])); break;
                case PixelFormat::RGBA8: for (int c = 0; c < 4; ++c) out.push_back(ToByte(s[c])); break;
                case PixelFormat::G8: out.push_back(ToByte(s[0])); break;
                default: throw std::runtime_error("enhance: unsupported format");
                }
            }
        return;
    }

    bc7enc_compress_block_params bc7;
    bc7enc_compress_block_params_init(&bc7);
    const std::uint32_t bw = (img.width + 3) / 4, bh = (img.height + 3) / 4, bytes = BlockBytes(format);
    std::uint8_t block[16 * 4];
    std::uint8_t encoded[16];
    for (std::uint32_t by = 0; by < bh; ++by)
        for (std::uint32_t bx = 0; bx < bw; ++bx)
        {
            for (int py = 0; py < 4; ++py)
                for (int pxl = 0; pxl < 4; ++pxl)
                {
                    // Small mips: repeat edge pixels into the block.
                    const std::uint32_t x = std::min(img.width - 1, bx * 4 + pxl), y = std::min(img.height - 1, by * 4 + py);
                    const float* s = img.at(x, y);
                    for (int c = 0; c < 4; ++c)
                        block[(py * 4 + pxl) * 4 + c] = ToByte(s[c]);
                }
            switch (format)
            {
            case PixelFormat::BC1: rgbcx::encode_bc1(10, encoded, block, false, false); break;
            case PixelFormat::BC3: rgbcx::encode_bc3(10, encoded, block); break;
            case PixelFormat::BC4: rgbcx::encode_bc4(encoded, block, 4); break;
            case PixelFormat::BC5: rgbcx::encode_bc5(encoded, block, 0, 1, 4); break;
            case PixelFormat::BC7: bc7enc_compress_block(encoded, block, &bc7); break;
            default: throw std::runtime_error("enhance: unsupported block format");
            }
            out.insert(out.end(), encoded, encoded + bytes);
        }
}

// Large textures need a lot of memory while being processed (16 bytes per pixel, a few copies):
// let only a couple of them run at once.
class FBigJobs
{
public:
    void Acquire()
    {
        std::unique_lock<std::mutex> lock(m_mutex);
        m_cv.wait(lock, [this] { return m_running < 2; });
        ++m_running;
    }
    void Release()
    {
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            --m_running;
        }
        m_cv.notify_one();
    }

private:
    std::mutex m_mutex;
    std::condition_variable m_cv;
    int m_running = 0;
};

FBigJobs& BigJobs()
{
    static FBigJobs jobs;
    return jobs;
}

bool HasTransparentTexels(const Rgba& img)
{
    for (std::size_t i = 3; i < img.px.size(); i += 4)
        if (img.px[i] < 0.5f)
            return true;
    return false;
}

bool IsColourRole(TextureRole role)
{
    return role == TextureRole::Diffuse || role == TextureRole::Detail;
}

bool IsUpscaleRole(TextureRole role)
{
    return IsColourRole(role) || role == TextureRole::Bump || role == TextureRole::BumpError || role == TextureRole::Normal;
}
} // namespace

bool EnhanceTexture(TextureImage& image, TextureRole role, const TextureEnhanceOptions& options)
{
    if (!options.enabled || image.kind != TextureKind::Texture2D || image.faces != 1 || image.depth != 1 || !IsUpscaleRole(role) ||
        image.format == PixelFormat::RGBA16F || image.format == PixelFormat::Unknown || image.mips.empty())
        return false;
    const std::uint32_t scale = std::max(1u, options.scale);
    if (image.width * scale > options.maxSize || image.height * scale > options.maxSize || image.width < 4 || image.height < 4)
        return false;

    InitEncoders();
    const bool bBig = static_cast<std::uint64_t>(image.width) * image.height * scale * scale > 2048ull * 2048ull;
    if (bBig)
        BigJobs().Acquire();
    struct FRelease
    {
        bool big;
        ~FRelease()
        {
            if (big)
                BigJobs().Release();
        }
    } release{bBig};

    Rgba top = Decode(image);
    const bool bTransparent = image.hasAlpha || HasTransparentTexels(top);

    // BC1 can't keep punch-through alpha through this encoder; BC2 has no encoder: use BC3.
    PixelFormat format = image.format;
    if (format == PixelFormat::BC2 || (format == PixelFormat::BC1 && bTransparent))
        format = PixelFormat::BC3;

    // One more mip than before (the new top level), down to the same smallest size.
    const std::size_t mipCount = image.mips.size() + (scale > 1 ? 1 : 0);

    // On the graphics card when there is one: upscale, sharpen, mips and block compression.
    if (options.gpu && (format == PixelFormat::BC1 || format == PixelFormat::BC3 || format == PixelFormat::BC4 || format == PixelFormat::BC5))
    {
        GpuTextureJob job;
        job.width = image.width;
        job.height = image.height;
        job.scale = scale;
        job.colour = IsColourRole(role);
        job.sharpen = options.sharpen;
        job.contrast = options.contrast;
        job.format = format;
        job.mipCount = static_cast<std::uint32_t>(mipCount);
        job.rgba.resize(static_cast<std::size_t>(image.width) * image.height * 4);
        for (std::size_t i = 0; i < job.rgba.size(); ++i)
            job.rgba[i] = ToByte(top.px[i]);
        GpuTextureResult gpu;
        if (options.gpu(job, gpu) && !gpu.mips.empty())
        {
            TextureImage result = image;
            result.format = format;
            result.width = gpu.width;
            result.height = gpu.height;
            result.mips = std::move(gpu.mips);
            result.data = std::move(gpu.data);
            result.hasAlpha = image.hasAlpha || (format == PixelFormat::BC3 && bTransparent);
            image = std::move(result);
            return true;
        }
        // GPU unavailable or failed: carry on on the CPU.
    }
    if (scale > 1)
        top = Upscale(top, scale);
    if (IsColourRole(role))
        SharpenAndContrast(top, options.sharpen, options.contrast);
    TextureImage result = image;
    result.format = format;
    result.width = top.width;
    result.height = top.height;
    result.mips.clear();
    result.data.clear();
    Rgba level = std::move(top);
    for (std::size_t m = 0; m < mipCount; ++m)
    {
        if (m > 0)
            level = Downsample(level);
        const std::size_t before = result.data.size();
        Encode(level, format, result.data);
        NtexMip mip;
        mip.width = level.width;
        mip.height = level.height;
        mip.depth = 1;
        mip.dataSize = result.data.size() - before;
        result.mips.push_back(mip);
        if (level.width == 1 && level.height == 1)
            break;
    }
    result.hasAlpha = image.hasAlpha || (format == PixelFormat::BC3 && bTransparent);
    image = std::move(result);
    return true;
}
bool DecodeNtex(const Bytes& ntex, DecodedTexture& out, std::string* error)
{
    try
    {
        if (ntex.size() < sizeof(NtexHeader))
            throw std::runtime_error("not an .ntex file");
        NtexHeader h;
        std::memcpy(&h, ntex.data(), sizeof h);
        if (h.magic != kNtexMagic || h.version != kNtexVersion)
            throw std::runtime_error("not an .ntex file (or another version)");
        if (h.kind != TextureKind::Texture2D || h.mipCount == 0)
            throw std::runtime_error("only 2D textures can be decoded");
        const std::size_t mipTable = sizeof(NtexHeader) + std::size_t(h.mipCount) * sizeof(NtexMip);
        if (ntex.size() < mipTable)
            throw std::runtime_error("truncated .ntex");
        TextureImage image;
        image.format = h.format;
        image.kind = h.kind;
        image.width = h.width;
        image.height = h.height;
        image.mips.resize(h.mipCount);
        std::memcpy(image.mips.data(), ntex.data() + sizeof(NtexHeader), std::size_t(h.mipCount) * sizeof(NtexMip));
        image.data.assign(ntex.begin() + static_cast<std::ptrdiff_t>(mipTable), ntex.end());
        const Rgba rgba = Decode(image);
        out.width = rgba.width;
        out.height = rgba.height;
        out.role = h.role;
        out.srgb = (h.flags & NtexFlagSrgb) != 0;
        out.hasAlpha = (h.flags & NtexFlagHasAlpha) != 0;
        out.bgra.resize(std::size_t(out.width) * out.height * 4);
        for (std::size_t i = 0; i < std::size_t(out.width) * out.height; ++i)
        {
            const float* p = &rgba.px[i * 4];
            auto q = [](float v) { return static_cast<std::uint8_t>(std::clamp(v, 0.0f, 1.0f) * 255.0f + 0.5f); };
            out.bgra[i * 4 + 0] = q(p[2]);
            out.bgra[i * 4 + 1] = q(p[1]);
            out.bgra[i * 4 + 2] = q(p[0]);
            out.bgra[i * 4 + 3] = q(p[3]);
        }
        return true;
    }
    catch (const std::exception& e)
    {
        if (error)
            *error = e.what();
        return false;
    }
}
} // namespace noolith
