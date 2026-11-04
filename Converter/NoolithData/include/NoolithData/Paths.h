#pragma once

// UTF-8 <-> std::filesystem::path conversions that compile the same in C++17 and C++20
// (C++20 changed u8string() to return std::u8string and deprecated u8path()).

#include <filesystem>
#include <string>

namespace noolith
{
inline std::string PathToUtf8(const std::filesystem::path& path)
{
#if defined(__cpp_char8_t)
    const std::u8string s = path.u8string();
    return std::string(s.begin(), s.end());
#else
    return path.u8string();
#endif
}

inline std::filesystem::path PathFromUtf8(const std::string& utf8)
{
#if defined(__cpp_char8_t)
    return std::filesystem::path(std::u8string(utf8.begin(), utf8.end()));
#else
    return std::filesystem::u8path(utf8);
#endif
}
} // namespace noolith
