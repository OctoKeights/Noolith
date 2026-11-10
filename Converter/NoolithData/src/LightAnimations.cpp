#include "NoolithData/LightAnimations.h"

#include <algorithm>
#include <cctype>
#include <cmath>

namespace noolith
{
namespace
{
constexpr std::uint32_t kChunkVersion = 0x0000;
constexpr std::uint32_t kChunkItemList = 0x0001;
constexpr std::uint32_t kChunkItemCommon = 0x0001;
constexpr std::uint32_t kChunkItemKeys = 0x0002;

std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

/** Fcolor::lerp then get(): per channel, 0..255. */
std::uint32_t Lerp(std::uint32_t a, std::uint32_t b, float t)
{
    std::uint32_t out = 0;
    for (int shift = 0; shift < 32; shift += 8)
    {
        const float ca = static_cast<float>((a >> shift) & 0xFF) / 255.0f;
        const float cb = static_cast<float>((b >> shift) & 0xFF) / 255.0f;
        const float c = std::clamp(ca + (cb - ca) * t, 0.0f, 1.0f);
        out |= static_cast<std::uint32_t>(std::lround(c * 255.0f) & 0xFF) << shift;
    }
    return out;
}
} // namespace

std::uint32_t LightAnimation::Interpolate(int frame) const
{
    if (keys.empty())
        return 0xFFFFFFFFu;
    const auto exact = keys.find(frame);
    if (exact != keys.end())
        return exact->second;
    auto next = keys.upper_bound(frame);
    if (next == keys.end())
        return std::prev(next)->second;
    if (next == keys.begin())
        return next->second;
    const auto prev = std::prev(next);
    const float t = static_cast<float>(frame - prev->first) / static_cast<float>(next->first - prev->first);
    return Lerp(prev->second, next->second, t);
}

std::uint32_t LightAnimation::Calculate(float t) const
{
    const float length = static_cast<float>(std::max(frameCount, 1)) / (fps > 0.0f ? fps : 15.0f);
    const int frame = static_cast<int>(std::floor(std::fmod(std::max(t, 0.0f), length) * fps));
    return Interpolate(std::min(frame, frameCount));
}

void LightAnimation::Color(float t, float rgba[4]) const
{
    const std::uint32_t c = Calculate(t);
    rgba[0] = static_cast<float>((c >> 16) & 0xFF) / 255.0f;
    rgba[1] = static_cast<float>((c >> 8) & 0xFF) / 255.0f;
    rgba[2] = static_cast<float>(c & 0xFF) / 255.0f;
    rgba[3] = static_cast<float>((c >> 24) & 0xFF) / 255.0f;
}

bool LightAnimationLibrary::Load(const Bytes& data)
{
    items.clear();
    try
    {
        const ByteReader file(data);
        std::uint16_t version = 0;
        if (auto v = file.Chunk(kChunkVersion))
            version = v->U16();
        const auto list = file.Chunk(kChunkItemList);
        if (!list)
            return false;
        for (std::uint32_t id = 0;; ++id)
        {
            const auto item = list->Chunk(id);
            if (!item)
                break;
            LightAnimation a;
            if (auto common = item->Chunk(kChunkItemCommon))
            {
                a.name = Lower(common->StringZ());
                a.fps = common->F32();
                a.frameCount = static_cast<int>(common->U32());
            }
            if (auto k = item->Chunk(kChunkItemKeys))
            {
                const std::uint32_t count = k->U32();
                k->NeedItems(count, 8);
                for (std::uint32_t i = 0; i < count; ++i)
                {
                    const int frame = static_cast<int>(k->U32());
                    std::uint32_t color = k->U32();
                    if (version == 0)
                    {
                        // subst_alpha(bgr2rgb(c), alpha(c)): the old files kept blue in the low byte.
                        color = (color & 0xFF00FF00u) | ((color >> 16) & 0xFFu) | ((color & 0xFFu) << 16);
                    }
                    a.keys[frame] = color;
                }
            }
            items.push_back(std::move(a));
        }
        return true;
    }
    catch (const std::exception&)
    {
        items.clear();
        return false;
    }
}

const LightAnimation* LightAnimationLibrary::Find(const std::string& name) const
{
    const std::string n = Lower(name);
    for (const LightAnimation& a : items)
        if (a.name == n)
            return &a;
    return nullptr;
}
} // namespace noolith
