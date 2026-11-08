#pragma once

// The games' videos (.ogm: Ogg with a Theora video stream), as X-Ray plays them on its UI and
// level surfaces (OpenXRay xrEngine/xrTheora_Surface, xrTheora_Stream): decoded frame by frame
// by the time played, looping, into a BGRA picture the size X-Ray gives the surface (the next
// powers of two, the video in the top-left corner: the UI's texture rects count texels of it).
// A "<name>#alpha.ogm" next to a video carries its alpha, as brightness.
//
// Built with libtheora's decoder and libogg (Source/ThirdParty/Theora). Without them
// (NOOLITH_WITH_THEORA 0) Open fails and nothing else changes.

#include "NoolithData/Export.h"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class TheoraVideo
{
public:
    NOOLITH_DATA_API TheoraVideo();
    NOOLITH_DATA_API ~TheoraVideo();
    TheoraVideo(const TheoraVideo&) = delete;
    TheoraVideo& operator=(const TheoraVideo&) = delete;

    /** True when this build can decode videos at all. */
    NOOLITH_DATA_API static bool Supported();

    /** Opens a video from the file's bytes. False (and why) if it has no Theora stream. */
    NOOLITH_DATA_API bool Open(std::vector<std::uint8_t> bytes, std::string* error = nullptr);
    /** The alpha video ("#alpha.ogm"): same size and length; its brightness becomes the alpha. */
    NOOLITH_DATA_API bool OpenAlpha(std::vector<std::uint8_t> bytes);

    /** The video's own size, and the surface's (the next powers of two). */
    NOOLITH_DATA_API int Width() const;
    NOOLITH_DATA_API int Height() const;
    NOOLITH_DATA_API int SurfaceWidth() const;
    NOOLITH_DATA_API int SurfaceHeight() const;
    NOOLITH_DATA_API double Fps() const;
    NOOLITH_DATA_API std::uint32_t DurationMs() const;

    /**
     * Brings the picture to the frame playing timeMs after the start (looping when loop, else
     * holding the last frame). True if the picture changed.
     */
    NOOLITH_DATA_API bool Update(std::uint32_t timeMs, bool loop = true);

    /** The surface, SurfaceWidth x SurfaceHeight BGRA bytes (rows top to bottom). */
    const std::vector<std::uint8_t>& Bgra() const { return pixels; }

private:
    struct Stream;
    std::unique_ptr<Stream> color, alpha;
    std::vector<std::uint8_t> pixels;
    void Convert();
};
} // namespace noolith
