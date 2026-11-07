#include "NoolithData/Archive.h"
#include "NoolithData/Paths.h"

#include <algorithm>
#include <cctype>
#include <cstring>
#include <stdexcept>

namespace noolith
{
namespace
{
constexpr std::uint32_t kCompressedFlag = 0x80000000u;
constexpr std::uint32_t kHeaderChunk = 666;
constexpr std::uint32_t kTableChunk = 1;

// A real file table never expands more than ~15x; the cap stops a wrong key decoding garbage.
constexpr std::size_t kMaxTableExpansion = 64;

std::uint16_t ReadU16(const std::uint8_t* p) { return static_cast<std::uint16_t>(p[0] | (p[1] << 8)); }
std::uint32_t ReadU32(const std::uint8_t* p)
{
    return static_cast<std::uint32_t>(p[0]) | (static_cast<std::uint32_t>(p[1]) << 8) |
        (static_cast<std::uint32_t>(p[2]) << 16) | (static_cast<std::uint32_t>(p[3]) << 24);
}

std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

std::string Trim(const std::string& s)
{
    const auto first = s.find_first_not_of(" \t\r\n\"");
    if (first == std::string::npos)
        return {};
    const auto last = s.find_last_not_of(" \t\r\n\"");
    return s.substr(first, last - first + 1);
}

// Parses a decoded file table. Returns nothing if it doesn't look like a valid table.
std::optional<std::vector<ArchiveEntry>> ParseTable(const Bytes& table, std::uint64_t archiveSize)
{
    std::vector<ArchiveEntry> entries;
    std::size_t o = 0;
    while (o + 2 <= table.size())
    {
        const std::uint16_t recordSize = ReadU16(&table[o]);
        // record: u32 size_real, u32 size_compr, u32 crc, name, u32 offset
        if (recordSize < 16 || o + 2 + recordSize > table.size())
            return std::nullopt;
        const std::uint8_t* r = &table[o + 2];

        ArchiveEntry e;
        e.sizeReal = ReadU32(r + 0);
        e.sizeCompressed = ReadU32(r + 4);
        e.crc = ReadU32(r + 8);
        const std::size_t nameLength = recordSize - 16u;
        e.name = ToLower(std::string(reinterpret_cast<const char*>(r + 12), nameLength));
        std::replace(e.name.begin(), e.name.end(), '/', '\\');
        e.offset = ReadU32(r + 12 + nameLength);

        if (!e.IsDirectory() && static_cast<std::uint64_t>(e.offset) + e.sizeCompressed > archiveSize)
            return std::nullopt;

        entries.push_back(std::move(e));
        o += 2u + recordSize;
    }
    if (entries.empty())
        return std::nullopt;
    return entries;
}
} // namespace

Archive::Archive(const std::filesystem::path& path) : m_path(path)
{
    m_file.open(path, std::ios::binary);
    if (!m_file)
        throw std::runtime_error("cannot open " + PathToUtf8(path));
    m_size = std::filesystem::file_size(path);

    // Like open_chunk (xrCore/LocatorAPI.cpp), find each chunk from the start of the file, so the
    // header counts wherever it is.
    struct Found
    {
        bool found = false;
        bool compressed = false;
        std::uint64_t offset = 0;
        std::uint32_t size = 0;
    } header, table;
    for (std::uint64_t pos = 0; pos + 8 <= m_size && !(header.found && table.found);)
    {
        std::uint8_t head[8];
        m_file.seekg(static_cast<std::streamoff>(pos));
        if (!m_file.read(reinterpret_cast<char*>(head), 8))
            break;
        const std::uint32_t type = ReadU32(head);
        const std::uint32_t size = ReadU32(head + 4);
        const std::uint32_t id = type & ~kCompressedFlag;
        pos += 8;
        if (pos + size > m_size)
            break;
        Found* chunk = id == kHeaderChunk ? &header : id == kTableChunk ? &table : nullptr;
        if (chunk && !chunk->found)
            *chunk = {true, (type & kCompressedFlag) != 0, pos, size};
        pos += size;
    }
    if (!table.found)
        throw std::runtime_error("no file table found in " + PathToUtf8(path));

    auto readChunk = [&](const Found& chunk) {
        Bytes raw(chunk.size);
        m_file.clear();
        m_file.seekg(static_cast<std::streamoff>(chunk.offset));
        if (!m_file.read(reinterpret_cast<char*>(raw.data()), static_cast<std::streamsize>(raw.size())))
            throw std::runtime_error("read error in " + PathToUtf8(path));
        return raw;
    };
    if (header.found)
    {
        const Bytes raw = readChunk(header);
        m_header.assign(raw.begin(), raw.end());
    }

    const Bytes raw = readChunk(table);
    // SoC original archives have no header and an encrypted table.
    const bool mayBeEncrypted = m_header.empty();
    const TableEncoding attempts[] = {TableEncoding::Plain, TableEncoding::EncryptedWorldwide, TableEncoding::EncryptedRussian};
    for (TableEncoding attempt : attempts)
    {
        if (attempt != TableEncoding::Plain && !mayBeEncrypted)
            break;
        Bytes data = raw;
        if (attempt == TableEncoding::EncryptedWorldwide)
            TrivialDecrypt(data.data(), data.size(), XrKey::Worldwide);
        else if (attempt == TableEncoding::EncryptedRussian)
            TrivialDecrypt(data.data(), data.size(), XrKey::Russian);

        if (table.compressed)
        {
            const std::size_t cap = static_cast<std::size_t>(
                std::min<std::uint64_t>(m_size, static_cast<std::uint64_t>(table.size) * kMaxTableExpansion));
            auto decoded = LzHufDecompress(data.data(), data.size(), cap);
            if (!decoded)
                continue;
            data = std::move(*decoded);
        }
        if (auto entries = ParseTable(data, m_size))
        {
            m_entries = std::move(*entries);
            m_encoding = attempt;
            return;
        }
    }
    throw std::runtime_error("cannot read the file table of " + PathToUtf8(path));
}

std::string Archive::HeaderValue(const std::string& key) const
{
    std::size_t start = 0;
    while (start < m_header.size())
    {
        std::size_t end = m_header.find('\n', start);
        if (end == std::string::npos)
            end = m_header.size();
        const std::string line = m_header.substr(start, end - start);
        const auto eq = line.find('=');
        if (eq != std::string::npos && ToLower(Trim(line.substr(0, eq))) == key)
            return Trim(line.substr(eq + 1));
        start = end + 1;
    }
    return {};
}

std::string Archive::EntryPoint() const { return HeaderValue("entry_point"); }

bool Archive::AutoLoad() const
{
    const std::string v = ToLower(HeaderValue("auto_load"));
    return v.empty() || v == "true" || v == "on" || v == "1";
}

Bytes Archive::Read(const ArchiveEntry& entry, bool* crcMatches) const
{
    if (crcMatches)
        *crcMatches = true;
    if (entry.IsDirectory())
        return {};

    Bytes stored(entry.sizeCompressed);
    {
        std::lock_guard<std::mutex> lock(m_readMutex);
        m_file.clear();
        m_file.seekg(static_cast<std::streamoff>(entry.offset));
        m_file.read(reinterpret_cast<char*>(stored.data()), static_cast<std::streamsize>(stored.size()));
        if (!m_file)
            throw std::runtime_error("read error: " + entry.name);
    }

    Bytes data;
    if (entry.sizeCompressed == entry.sizeReal)
    {
        data = std::move(stored);
    }
    else
    {
        auto decoded = Lzo1xDecompress(stored.data(), stored.size(), entry.sizeReal);
        if (!decoded)
            throw std::runtime_error("decompression failed: " + entry.name);
        data = std::move(*decoded);
    }

    if (crcMatches)
        *crcMatches = Crc32(data.data(), data.size()) == entry.crc;
    return data;
}

bool IsArchiveFileName(const std::filesystem::path& path)
{
    const std::string name = ToLower(PathToUtf8(path.filename()));
    if (name == "thumbs.db" || name.size() < 3)
        return false;
    const auto dot = name.rfind('.');
    if (dot == std::string::npos)
        return false;
    const std::string ext = name.substr(dot + 1);
    // db, db0..db9, dba..dbz, db10..; xdb, xdb0..
    auto suffixOk = [](const std::string& s) {
        return s.size() <= 2 && std::all_of(s.begin(), s.end(), [](unsigned char c) { return std::isalnum(c); });
    };
    if (ext.rfind("db", 0) == 0)
        return suffixOk(ext.substr(2));
    if (ext.rfind("xdb", 0) == 0)
        return suffixOk(ext.substr(3));
    return false;
}

const char* ToString(TableEncoding encoding)
{
    switch (encoding)
    {
    case TableEncoding::Plain: return "plain";
    case TableEncoding::EncryptedWorldwide: return "encrypted (worldwide key)";
    case TableEncoding::EncryptedRussian: return "encrypted (russian key)";
    }
    return "?";
}
} // namespace noolith
