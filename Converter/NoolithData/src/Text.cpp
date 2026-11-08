#include "NoolithData/Text.h"

#include <algorithm>
#include <cctype>
#include <cstdio>

namespace noolith
{
namespace
{
// Unicode code points for Windows-1251 bytes 0x80-0xBF (0xC0-0xFF map to U+0410-U+044F).
constexpr char16_t kCp1251High[64] = {
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
};

void AppendUtf8(std::string& out, char32_t cp)
{
    if (cp < 0x80)
        out += static_cast<char>(cp);
    else if (cp < 0x800)
    {
        out += static_cast<char>(0xC0 | (cp >> 6));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
    else
    {
        out += static_cast<char>(0xE0 | (cp >> 12));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
}

std::string Trim(const std::string& s)
{
    const auto first = s.find_first_not_of(" \t\r\n");
    if (first == std::string::npos)
        return {};
    const auto last = s.find_last_not_of(" \t\r\n");
    return s.substr(first, last - first + 1);
}

std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}
} // namespace

std::string Cp1251ToUtf8(const std::string& text)
{
    std::string out;
    out.reserve(text.size() * 2);
    for (unsigned char c : text)
    {
        if (c < 0x80)
            out += static_cast<char>(c);
        else if (c >= 0xC0)
            AppendUtf8(out, 0x0410 + (c - 0xC0));
        else
            AppendUtf8(out, kCp1251High[c - 0x80]);
    }
    return out;
}

std::string Utf8ToCp1251(const std::string& text)
{
    std::string out;
    out.reserve(text.size());
    std::size_t i = 0;
    while (i < text.size())
    {
        const unsigned char c = static_cast<unsigned char>(text[i]);
        char32_t cp;
        std::size_t n;
        if (c < 0x80)
        {
            cp = c;
            n = 1;
        }
        else if ((c >> 5) == 0x6 && i + 1 < text.size())
        {
            cp = ((c & 0x1F) << 6) | (static_cast<unsigned char>(text[i + 1]) & 0x3F);
            n = 2;
        }
        else if ((c >> 4) == 0xE && i + 2 < text.size())
        {
            cp = ((c & 0x0F) << 12) | ((static_cast<unsigned char>(text[i + 1]) & 0x3F) << 6) | (static_cast<unsigned char>(text[i + 2]) & 0x3F);
            n = 3;
        }
        else if ((c >> 3) == 0x1E && i + 3 < text.size())
        {
            cp = 0xFFFD;
            n = 4;
        }
        else
        {
            cp = 0xFFFD;
            n = 1;
        }
        i += n;
        if (cp < 0x80)
            out += static_cast<char>(cp);
        else if (cp >= 0x0410 && cp <= 0x044F)
            out += static_cast<char>(0xC0 + (cp - 0x0410));
        else
        {
            char mapped = '?';
            for (int k = 0; k < 64; ++k)
                if (kCp1251High[k] == cp)
                {
                    mapped = static_cast<char>(0x80 + k);
                    break;
                }
            out += mapped;
        }
    }
    return out;
}

bool IsValidUtf8(const std::string& text)
{
    std::size_t i = 0;
    while (i < text.size())
    {
        const unsigned char c = static_cast<unsigned char>(text[i]);
        std::size_t n = c < 0x80 ? 0 : (c >> 5) == 0x6 ? 1 : (c >> 4) == 0xE ? 2 : (c >> 3) == 0x1E ? 3 : 99;
        if (n == 99 || i + n >= text.size() + (n == 0 ? 1 : 0))
            return false;
        for (std::size_t k = 1; k <= n; ++k)
            if ((static_cast<unsigned char>(text[i + k]) >> 6) != 0x2)
                return false;
        i += n + 1;
    }
    return true;
}

std::string ToUtf8(const std::string& text)
{
    if (text.size() >= 3 && static_cast<unsigned char>(text[0]) == 0xEF && static_cast<unsigned char>(text[1]) == 0xBB &&
        static_cast<unsigned char>(text[2]) == 0xBF)
        return text.substr(3);
    return IsValidUtf8(text) ? text : Cp1251ToUtf8(text);
}

Ltx::Ltx(const std::string& text)
{
    Section* current = nullptr;
    std::size_t start = 0;
    while (start <= text.size())
    {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos)
            end = text.size();
        std::string line = text.substr(start, end - start);
        start = end + 1;

        const auto comment = line.find(';');
        if (comment != std::string::npos)
            line.erase(comment);
        line = Trim(line);
        if (line.empty())
            continue;

        if (line[0] == '[')
        {
            const auto close = line.find(']');
            const std::string name = ToLower(Trim(line.substr(1, close == std::string::npos ? std::string::npos : close - 1)));
            current = &m_sections[name];
            continue;
        }
        if (!current || line[0] == '#')
            continue;
        const auto eq = line.find('=');
        if (eq == std::string::npos)
            current->emplace_back(ToLower(Trim(line)), std::string());
        else
            current->emplace_back(ToLower(Trim(line.substr(0, eq))), Trim(line.substr(eq + 1)));
    }
}

const Ltx::Section* Ltx::Find(const std::string& section) const
{
    const auto it = m_sections.find(ToLower(section));
    return it == m_sections.end() ? nullptr : &it->second;
}

std::string JsonEscape(const std::string& s)
{
    std::string out;
    out.reserve(s.size() + 8);
    for (unsigned char c : s)
    {
        switch (c)
        {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
            if (c < 0x20)
            {
                char buf[8];
                std::snprintf(buf, sizeof buf, "\\u%04x", c);
                out += buf;
            }
            else
                out += static_cast<char>(c);
        }
    }
    return out;
}
} // namespace noolith
