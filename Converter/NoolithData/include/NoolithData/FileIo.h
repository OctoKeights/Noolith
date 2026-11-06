#pragma once

// File system helpers shared by the converter steps.

#include "NoolithData/Paths.h"

#include <atomic>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <stdexcept>
#include <string>
#include <system_error>

namespace noolith
{
// Writes a file through a temporary file next to it and a rename, so neither a reader nor an
// interrupted run is left with a half-written file. Throws std::runtime_error (or
// std::filesystem::filesystem_error) if anything fails.
inline void WriteFileAtomic(const std::filesystem::path& path, const void* data, std::size_t size)
{
    namespace fs = std::filesystem;
    if (!path.parent_path().empty())
        fs::create_directories(path.parent_path());

    static std::atomic<unsigned> counter{0};
    fs::path temp = path;
    temp += ".tmp" + std::to_string(counter++);
    std::error_code ec;
    {
        std::ofstream f(temp, std::ios::binary | std::ios::trunc);
        if (f && size)
            f.write(static_cast<const char*>(data), static_cast<std::streamsize>(size));
        f.close();
        if (!f)
        {
            fs::remove(temp, ec);
            throw std::runtime_error("cannot write " + PathToUtf8(path));
        }
    }
    fs::rename(temp, path, ec); // replaces an existing file
    if (ec)
    {
        std::error_code ignored;
        fs::remove(temp, ignored);
        throw std::runtime_error("cannot write " + PathToUtf8(path) + ": " + ec.message());
    }
}

// Calls fn(const directory_entry&) for every entry of dir, recursing into subfolders if asked and
// skipping folders that may not be read. Never throws itself: returns false if the listing
// stopped early on an error (ec tells why). A missing dir lists nothing and returns false.
template <typename Fn>
bool ForEachDirectoryEntry(const std::filesystem::path& dir, bool recursive, Fn&& fn, std::error_code& ec)
{
    namespace fs = std::filesystem;
    ec.clear();
    if (recursive)
    {
        fs::recursive_directory_iterator it(dir, fs::directory_options::skip_permission_denied, ec), end;
        for (; !ec && it != end; it.increment(ec))
            fn(*it);
    }
    else
    {
        fs::directory_iterator it(dir, fs::directory_options::skip_permission_denied, ec), end;
        for (; !ec && it != end; it.increment(ec))
            fn(*it);
    }
    return !ec;
}
} // namespace noolith
