#pragma once

// Light colour animations (lanims.xr: OpenXRay xrEngine/LightAnimLibrary.cpp, CLAItem and
// ELightAnimLibrary): named colour key frames that lamps, campfires and anomalies cycle through.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
/** One animation (CLAItem): colours keyed by frame. */
struct LightAnimation
{
    std::string name;
    float fps = 15.0f;
    int frameCount = 1;
    std::map<int, std::uint32_t> keys; // frame -> 0xAARRGGBB

    /** CLAItem::CalculateRGB: the colour at time t (s), looping. */
    NOOLITH_DATA_API std::uint32_t Calculate(float t) const;
    /** The same, as 0..1 red, green, blue, alpha. */
    NOOLITH_DATA_API void Color(float t, float rgba[4]) const;
    /** CLAItem::InterpolateRGB */
    NOOLITH_DATA_API std::uint32_t Interpolate(int frame) const;
};

class LightAnimationLibrary
{
public:
    /** Parses lanims.xr; false if it doesn't decode. */
    NOOLITH_DATA_API bool Load(const Bytes& data);
    /** By name (case-insensitive); nullptr if there's none. */
    NOOLITH_DATA_API const LightAnimation* Find(const std::string& name) const;
    const std::vector<LightAnimation>& Items() const { return items; }

private:
    std::vector<LightAnimation> items;
};
} // namespace noolith
