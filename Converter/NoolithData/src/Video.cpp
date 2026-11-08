#include "NoolithData/Video.h"

#ifndef NOOLITH_WITH_THEORA
#define NOOLITH_WITH_THEORA 0
#endif

#if NOOLITH_WITH_THEORA
#include <ogg/ogg.h>
#include <theora/theoradec.h>
#endif

#include <algorithm>
#include <cmath>
#include <cstring>

namespace noolith
{
namespace
{
int NextPow2(int v)
{
    int p = 1;
    while (p < v)
        p <<= 1;
    return p;
}
} // namespace

#if NOOLITH_WITH_THEORA

// One Theora stream: its packets (the file demuxed once), the decoder, and the frame shown.
struct TheoraVideo::Stream
{
    std::vector<std::vector<unsigned char>> headers; // the three header packets
    std::vector<std::vector<unsigned char>> frames;  // one packet per frame (empty: the same picture again)
    th_info info{};
    th_comment comment{};
    th_setup_info* setup = nullptr;
    th_dec_ctx* decoder = nullptr;
    th_ycbcr_buffer picture{};
    int current = -1; // the frame decoded last
    bool hasPicture = false;

    ~Stream()
    {
        if (decoder)
            th_decode_free(decoder);
        if (setup)
            th_setup_free(setup);
        th_comment_clear(&comment);
        th_info_clear(&info);
    }

    static ogg_packet Packet(std::vector<unsigned char>& bytes, ogg_int64_t number, bool first)
    {
        ogg_packet p{};
        p.packet = bytes.empty() ? nullptr : bytes.data();
        p.bytes = static_cast<long>(bytes.size());
        p.b_o_s = first ? 1 : 0;
        p.granulepos = -1;
        p.packetno = number;
        return p;
    }

    bool Open(const std::vector<std::uint8_t>& bytes, std::string* error)
    {
        // Demux: every page of the file, the first stream whose first packet is a Theora header.
        ogg_sync_state sync;
        ogg_sync_init(&sync);
        char* buffer = ogg_sync_buffer(&sync, static_cast<long>(bytes.size()));
        std::memcpy(buffer, bytes.data(), bytes.size());
        ogg_sync_wrote(&sync, static_cast<long>(bytes.size()));
        ogg_stream_state stream{};
        bool haveStream = false;
        int serial = 0;
        ogg_page page;
        for (int got; (got = ogg_sync_pageout(&sync, &page)) != 0;)
        {
            if (got < 0) // bytes skipped to the next page
                continue;
            if (!haveStream)
            {
                if (!ogg_page_bos(&page))
                    continue;
                ogg_stream_state probe;
                ogg_stream_init(&probe, ogg_page_serialno(&page));
                ogg_stream_pagein(&probe, &page);
                ogg_packet first;
                const bool theora = ogg_stream_packetpeek(&probe, &first) == 1 && first.bytes >= 7 && first.packet[0] == 0x80 &&
                                    std::memcmp(first.packet + 1, "theora", 6) == 0;
                if (!theora)
                {
                    ogg_stream_clear(&probe);
                    continue;
                }
                stream = probe;
                serial = ogg_page_serialno(&page);
                haveStream = true;
            }
            else if (ogg_page_serialno(&page) == serial)
            {
                ogg_stream_pagein(&stream, &page);
            }
            else
            {
                continue;
            }
            ogg_packet packet;
            while (ogg_stream_packetout(&stream, &packet) == 1)
            {
                std::vector<unsigned char> data(packet.packet, packet.packet + packet.bytes);
                if (headers.size() < 3 && packet.bytes > 0 && (packet.packet[0] & 0x80))
                    headers.push_back(std::move(data));
                else
                    frames.push_back(std::move(data));
            }
        }
        if (haveStream)
            ogg_stream_clear(&stream);
        ogg_sync_clear(&sync);
        if (headers.size() < 3)
        {
            if (error)
                *error = "no Theora video stream";
            return false;
        }

        th_info_init(&info);
        th_comment_init(&comment);
        for (std::size_t i = 0; i < headers.size(); ++i)
        {
            ogg_packet p = Packet(headers[i], static_cast<ogg_int64_t>(i), i == 0);
            if (th_decode_headerin(&info, &comment, &setup, &p) < 0)
            {
                if (error)
                    *error = "bad Theora headers";
                return false;
            }
        }
        if (frames.empty() || info.fps_numerator == 0 || info.fps_denominator == 0)
        {
            if (error)
                *error = "no frames";
            return false;
        }
        return Restart();
    }

    bool Restart()
    {
        if (decoder)
            th_decode_free(decoder);
        decoder = th_decode_alloc(&info, setup);
        current = -1;
        return decoder != nullptr;
    }

    double Fps() const { return static_cast<double>(info.fps_numerator) / static_cast<double>(info.fps_denominator); }

    // Decodes up to frame target (from the start again if it's behind). True if the picture changed.
    bool Seek(int target)
    {
        target = std::clamp(target, 0, static_cast<int>(frames.size()) - 1);
        if (target == current)
            return false;
        if (target < current && !Restart())
            return false;
        bool changed = false;
        while (current < target)
        {
            ++current;
            ogg_packet p = Packet(frames[static_cast<std::size_t>(current)], static_cast<ogg_int64_t>(current + 3), false);
            const int result = th_decode_packetin(decoder, &p, nullptr);
            if (result == 0)
                changed = true; // a new picture (TH_DUPFRAME: the same one again)
        }
        if (changed)
        {
            th_decode_ycbcr_out(decoder, picture);
            hasPicture = true;
        }
        return changed;
    }
};

TheoraVideo::TheoraVideo() = default;
TheoraVideo::~TheoraVideo() = default;

bool TheoraVideo::Supported() { return true; }

bool TheoraVideo::Open(std::vector<std::uint8_t> bytes, std::string* error)
{
    auto s = std::make_unique<Stream>();
    if (!s->Open(bytes, error))
        return false;
    color = std::move(s);
    alpha.reset();
    pixels.assign(static_cast<std::size_t>(SurfaceWidth()) * static_cast<std::size_t>(SurfaceHeight()) * 4u, 0);
    Update(0, true);
    return true;
}

bool TheoraVideo::OpenAlpha(std::vector<std::uint8_t> bytes)
{
    auto s = std::make_unique<Stream>();
    if (!color || !s->Open(bytes, nullptr) || s->info.pic_width != color->info.pic_width || s->info.pic_height != color->info.pic_height)
        return false;
    alpha = std::move(s);
    alpha->Seek(std::max(color->current, 0));
    Convert();
    return true;
}

int TheoraVideo::Width() const { return color ? static_cast<int>(color->info.pic_width) : 0; }
int TheoraVideo::Height() const { return color ? static_cast<int>(color->info.pic_height) : 0; }
int TheoraVideo::SurfaceWidth() const { return NextPow2(std::max(Width(), 1)); }
int TheoraVideo::SurfaceHeight() const { return NextPow2(std::max(Height(), 1)); }
double TheoraVideo::Fps() const { return color ? color->Fps() : 0.0; }

std::uint32_t TheoraVideo::DurationMs() const
{
    return color ? static_cast<std::uint32_t>(std::floor(static_cast<double>(color->frames.size()) * 1000.0 / color->Fps())) : 0;
}

bool TheoraVideo::Update(std::uint32_t timeMs, bool loop)
{
    if (!color)
        return false;
    const std::uint32_t total = std::max<std::uint32_t>(DurationMs(), 1);
    const std::uint32_t t = loop ? timeMs % total : std::min(timeMs, total - 1);
    const int frame = static_cast<int>(std::floor(static_cast<double>(t) * color->Fps() / 1000.0));
    bool changed = color->Seek(frame);
    if (alpha)
        changed |= alpha->Seek(frame);
    if (changed)
        Convert();
    return changed;
}

void TheoraVideo::Convert()
{
    if (!color || !color->hasPicture)
        return;
    // YCbCr (BT.601, video range) to BGRA, the picture region only, as CTheoraSurface does it.
    const th_info& info = color->info;
    const int xShift = info.pixel_fmt == TH_PF_444 ? 0 : 1;
    const int yShift = info.pixel_fmt == TH_PF_420 ? 1 : 0;
    const th_ycbcr_buffer& p = color->picture;
    const int width = Width(), height = Height(), surfaceWidth = SurfaceWidth();
    const int px = static_cast<int>(info.pic_x), py = static_cast<int>(info.pic_y);
    for (int y = 0; y < height; ++y)
    {
        const unsigned char* Y = p[0].data + (py + y) * p[0].stride;
        const unsigned char* U = p[1].data + ((py + y) >> yShift) * p[1].stride;
        const unsigned char* V = p[2].data + ((py + y) >> yShift) * p[2].stride;
        std::uint8_t* out = pixels.data() + static_cast<std::size_t>(y) * static_cast<std::size_t>(surfaceWidth) * 4u;
        for (int x = 0; x < width; ++x)
        {
            const int c = Y[px + x] - 16;
            const int d = U[(px + x) >> xShift] - 128;
            const int e = V[(px + x) >> xShift] - 128;
            out[x * 4 + 2] = static_cast<std::uint8_t>(std::clamp((298 * c + 409 * e + 128) >> 8, 0, 255));
            out[x * 4 + 1] = static_cast<std::uint8_t>(std::clamp((298 * c - 100 * d - 208 * e + 128) >> 8, 0, 255));
            out[x * 4 + 0] = static_cast<std::uint8_t>(std::clamp((298 * c + 516 * d + 128) >> 8, 0, 255));
            out[x * 4 + 3] = 255;
        }
    }
    if (alpha && alpha->hasPicture)
    {
        const th_ycbcr_buffer& a = alpha->picture;
        const int ax = static_cast<int>(alpha->info.pic_x), ay = static_cast<int>(alpha->info.pic_y);
        for (int y = 0; y < height; ++y)
        {
            const unsigned char* Y = a[0].data + (ay + y) * a[0].stride;
            std::uint8_t* out = pixels.data() + static_cast<std::size_t>(y) * static_cast<std::size_t>(surfaceWidth) * 4u;
            for (int x = 0; x < width; ++x)
                out[x * 4 + 3] = static_cast<std::uint8_t>(std::clamp((Y[ax + x] - 16) * 255 / 219, 0, 255));
        }
    }
}

#else // no Theora: videos don't open

struct TheoraVideo::Stream
{
};

TheoraVideo::TheoraVideo() = default;
TheoraVideo::~TheoraVideo() = default;
bool TheoraVideo::Supported() { return false; }
bool TheoraVideo::Open(std::vector<std::uint8_t>, std::string* error)
{
    if (error)
        *error = "this build has no Theora decoder";
    return false;
}
bool TheoraVideo::OpenAlpha(std::vector<std::uint8_t>) { return false; }
int TheoraVideo::Width() const { return 0; }
int TheoraVideo::Height() const { return 0; }
int TheoraVideo::SurfaceWidth() const { return 1; }
int TheoraVideo::SurfaceHeight() const { return 1; }
double TheoraVideo::Fps() const { return 0.0; }
std::uint32_t TheoraVideo::DurationMs() const { return 0; }
bool TheoraVideo::Update(std::uint32_t, bool) { return false; }
void TheoraVideo::Convert() {}

#endif
} // namespace noolith
