// Bounds-checked LZO1X decompressor: an independent implementation of the LZO1X stream format
// (what X-Ray's rtc_decompress reads). Contains no code from the LZO library.

#include "NoolithData/Compression.h"

namespace noolith
{
std::optional<Bytes> Lzo1xDecompress(const std::uint8_t* in, std::size_t inSize, std::size_t expectedSize)
{
    Bytes out;
    out.reserve(expectedSize);

    std::size_t ip = 0;
    std::size_t t = 0;
    std::size_t matchPos = 0; // index into out

    auto need = [&](std::size_t n) { return ip + n <= inSize; };
    auto copyLiterals = [&](std::size_t n) -> bool {
        if (!need(n) || out.size() + n > expectedSize)
            return false;
        out.insert(out.end(), in + ip, in + ip + n);
        ip += n;
        return true;
    };
    auto copyMatch = [&](std::size_t from, std::size_t n) -> bool {
        if (from >= out.size() || out.size() + n > expectedSize)
            return false;
        for (std::size_t i = 0; i < n; ++i)
            out.push_back(out[from + i]); // byte-by-byte: source may overlap destination
        return true;
    };
    // Computes out.size() - distance, failing on a look-behind past the start.
    auto behind = [&](std::size_t distance, std::size_t& pos) -> bool {
        if (distance > out.size())
            return false;
        pos = out.size() - distance;
        return true;
    };
    auto readLongLength = [&](std::size_t base) -> bool {
        while (true)
        {
            if (!need(1))
                return false;
            if (in[ip] != 0)
                break;
            t += 255;
            ++ip;
        }
        t += base + in[ip++];
        return true;
    };

    if (!need(1))
        return std::nullopt;

    if (in[ip] > 17)
    {
        t = in[ip++] - 17u;
        if (t < 4)
            goto match_next;
        if (!copyLiterals(t))
            return std::nullopt;
        goto first_literal_run;
    }

loop:
    if (!need(1))
        return std::nullopt;
    t = in[ip++];
    if (t >= 16)
        goto match;
    if (t == 0 && !readLongLength(15))
        return std::nullopt;
    if (!copyLiterals(t + 3))
        return std::nullopt;

first_literal_run:
    if (!need(1))
        return std::nullopt;
    t = in[ip++];
    if (t >= 16)
        goto match;
    if (!need(1) || !behind(1 + 0x0800 + (t >> 2) + (static_cast<std::size_t>(in[ip]) << 2), matchPos))
        return std::nullopt;
    ++ip;
    if (!copyMatch(matchPos, 3))
        return std::nullopt;
    goto match_done;

match:
    if (t >= 64)
    {
        if (!need(1) || !behind(1 + ((t >> 2) & 7) + (static_cast<std::size_t>(in[ip]) << 3), matchPos))
            return std::nullopt;
        ++ip;
        t = (t >> 5) - 1;
    }
    else if (t >= 32)
    {
        t &= 31;
        if (t == 0 && !readLongLength(31))
            return std::nullopt;
        if (!need(2) || !behind(1 + ((in[ip] >> 2) + (static_cast<std::size_t>(in[ip + 1]) << 6)), matchPos))
            return std::nullopt;
        ip += 2;
    }
    else if (t >= 16)
    {
        std::size_t distance = (t & 8) << 11;
        t &= 7;
        if (t == 0 && !readLongLength(7))
            return std::nullopt;
        if (!need(2))
            return std::nullopt;
        distance += (in[ip] >> 2) + (static_cast<std::size_t>(in[ip + 1]) << 6);
        ip += 2;
        if (distance == 0)
            goto eof_found;
        if (!behind(distance + 0x4000, matchPos))
            return std::nullopt;
    }
    else
    {
        if (!need(1) || !behind(1 + (t >> 2) + (static_cast<std::size_t>(in[ip]) << 2), matchPos))
            return std::nullopt;
        ++ip;
        if (!copyMatch(matchPos, 2))
            return std::nullopt;
        goto match_done;
    }
    if (!copyMatch(matchPos, t + 2))
        return std::nullopt;

match_done:
    t = in[ip - 2] & 3;
    if (t == 0)
        goto loop;

match_next:
    if (!copyLiterals(t) || !need(1))
        return std::nullopt;
    t = in[ip++];
    goto match;

eof_found:
    if (out.size() != expectedSize)
        return std::nullopt;
    return out;
}
} // namespace noolith
