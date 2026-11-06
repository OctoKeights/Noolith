#pragma once

// Reading X-Ray chunked binary data: a sequence of {u32 id (bit 31 = compressed), u32 size, data}.
// Used by OGF models, level files and many other X-Ray formats.

#include "NoolithData/Compression.h"

#include <cstdint>
#include <cstring>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

namespace noolith
{
// A bounds-checked little-endian reader over a byte range. Doesn't own the data.
class ByteReader
{
public:
    ByteReader() = default;
    ByteReader(const std::uint8_t* data, std::size_t size) : m_data(data), m_size(size) {}
    explicit ByteReader(const Bytes& bytes) : m_data(bytes.data()), m_size(bytes.size()) {}

    const std::uint8_t* Data() const { return m_data; }
    std::size_t Size() const { return m_size; }
    std::size_t Position() const { return m_pos; }
    std::size_t Remaining() const { return m_size - m_pos; }
    bool AtEnd() const { return m_pos >= m_size; }
    const std::uint8_t* Pointer() const { return m_data + m_pos; }

    void Seek(std::size_t pos)
    {
        if (pos > m_size)
            throw std::runtime_error("seek past end of data");
        m_pos = pos;
    }
    void Skip(std::size_t n) { Seek(m_pos + n); }

    void Read(void* out, std::size_t n)
    {
        Need(n);
        std::memcpy(out, m_data + m_pos, n);
        m_pos += n;
    }
    template <typename T>
    T Get()
    {
        T v;
        Read(&v, sizeof v);
        return v;
    }
    std::uint8_t U8() { return Get<std::uint8_t>(); }
    std::uint16_t U16() { return Get<std::uint16_t>(); }
    std::uint32_t U32() { return Get<std::uint32_t>(); }
    std::int16_t S16() { return Get<std::int16_t>(); }
    float F32() { return Get<float>(); }

    // Zero-terminated string (X-Ray "stringZ").
    std::string StringZ()
    {
        std::size_t n = 0;
        while (m_pos + n < m_size && m_data[m_pos + n] != 0)
            ++n;
        std::string s(reinterpret_cast<const char*>(m_data + m_pos), n);
        m_pos = std::min(m_size, m_pos + n + 1);
        return s;
    }

    // Line-terminated string (X-Ray "r_string"): at least one character, ended by CR/LF, which are skipped.
    std::string LineString()
    {
        const std::size_t start = m_pos;
        while (m_pos < m_size)
        {
            ++m_pos;
            if (m_pos < m_size && (m_data[m_pos] == 13 || m_data[m_pos] == 10))
                break;
        }
        std::string s(reinterpret_cast<const char*>(m_data + start), m_pos - start);
        while (m_pos < m_size && (m_data[m_pos] == 13 || m_data[m_pos] == 10))
            ++m_pos;
        return s;
    }

    // Throws unless `count` items of `itemSize` bytes each are left. Call it with a count read from
    // the file before allocating for that many items, so a broken count fails instead of asking
    // for gigabytes.
    void NeedItems(std::size_t count, std::size_t itemSize) const
    {
        if (itemSize != 0 && count > Remaining() / itemSize)
            throw std::runtime_error("count larger than the data");
    }

    // Reads `count` values of T (a plain-data type), checking the size before allocating.
    template <typename T>
    std::vector<T> Array(std::size_t count)
    {
        NeedItems(count, sizeof(T));
        std::vector<T> v(count);
        if (count)
            Read(v.data(), count * sizeof(T));
        return v;
    }

    // Sub-reader over the next n bytes; advances past them.
    ByteReader Sub(std::size_t n)
    {
        Need(n);
        ByteReader r(m_data + m_pos, n);
        m_pos += n;
        return r;
    }

    // Finds chunk `id` among the chunks in this reader (from the start) and returns its payload.
    // Compressed chunks are not supported here (OGF and level data never compress chunks).
    std::optional<ByteReader> Chunk(std::uint32_t id) const
    {
        std::size_t p = 0;
        while (p + 8 <= m_size)
        {
            std::uint32_t cid, size;
            std::memcpy(&cid, m_data + p, 4);
            std::memcpy(&size, m_data + p + 4, 4);
            p += 8;
            if (size > m_size - p)
                return std::nullopt;
            if ((cid & 0x7FFFFFFFu) == id)
                return ByteReader(m_data + p, size);
            p += size;
        }
        return std::nullopt;
    }

    ByteReader RequireChunk(std::uint32_t id, const char* what) const
    {
        auto c = Chunk(id);
        if (!c)
            throw std::runtime_error(std::string("missing chunk: ") + what);
        return *c;
    }

private:
    void Need(std::size_t n) const
    {
        if (n > m_size - m_pos)
            throw std::runtime_error("unexpected end of data");
    }

    const std::uint8_t* m_data = nullptr;
    std::size_t m_size = 0;
    std::size_t m_pos = 0;
};
} // namespace noolith
