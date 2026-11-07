#pragma once

// Reader for X-Ray .db / .xdb archives (every S.T.A.L.K.E.R. edition).
// Based on OpenXRay xrCore/LocatorAPI.cpp (MIT, OpenXRay contributors).
//
// Layout: a sequence of chunks, each {u32 id (bit 31 = compressed), u32 size, data}.
//   chunk 666  optional ini header (entry_point, auto_load)   - absent in SoC original archives
//   chunk 0    file data
//   chunk 1    file table, LZHuf-compressed; encrypted in SoC original archives
// Files inside are stored raw or LZO1X-compressed.

#include "NoolithData/Compression.h"

#include <cstdint>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

namespace noolith
{
struct ArchiveEntry
{
    std::string name;          // lower-case, '\' separators, relative to the archive's entry point
    std::uint32_t sizeReal = 0;
    std::uint32_t sizeCompressed = 0;
    std::uint32_t crc = 0;     // CRC-32 of the uncompressed data
    std::uint32_t offset = 0;  // absolute offset in the archive file

    bool IsDirectory() const { return !name.empty() && name.back() == '\\'; }
};

enum class TableEncoding
{
    Plain,
    EncryptedWorldwide,
    EncryptedRussian
};

class Archive
{
public:
    // Opens the archive and reads its file table. Throws std::runtime_error on failure.
    explicit Archive(const std::filesystem::path& path);

    const std::filesystem::path& Path() const { return m_path; }
    const std::vector<ArchiveEntry>& Entries() const { return m_entries; }
    TableEncoding Encoding() const { return m_encoding; }

    // Raw ini text of chunk 666, empty if absent.
    const std::string& HeaderText() const { return m_header; }
    // Value of entry_point from the header, e.g. "$fs_root$\gamedata\". Empty if absent.
    std::string EntryPoint() const;
    // False when the header says auto_load = false (multiplayer map archives).
    bool AutoLoad() const;

    // Reads and decompresses one file. Thread-safe. Throws std::runtime_error if it can't be read
    // or decompressed. The game never checks the CRC (CLocatorAPI::r_open), so a mismatch doesn't
    // fail: crcMatches (if given) says whether it matched.
    Bytes Read(const ArchiveEntry& entry, bool* crcMatches = nullptr) const;

private:
    std::string HeaderValue(const std::string& key) const;

    std::filesystem::path m_path;
    mutable std::ifstream m_file;
    mutable std::mutex m_readMutex;
    std::uint64_t m_size = 0;
    std::string m_header;
    TableEncoding m_encoding = TableEncoding::Plain;
    std::vector<ArchiveEntry> m_entries;
};

// True for file names X-Ray treats as archives (*.db*, *.xdb*), excluding Windows thumbnail caches.
bool IsArchiveFileName(const std::filesystem::path& path);

const char* ToString(TableEncoding encoding);
} // namespace noolith
