#pragma once

// Text helpers: encodings, X-Ray .ltx (ini) files and minimal JSON output.

#include "NoolithData/Compression.h"

#include <map>
#include <string>
#include <utility>
#include <vector>

namespace noolith
{
// Converts Windows-1251 (the original games' encoding) to UTF-8.
std::string Cp1251ToUtf8(const std::string& text);

// Converts UTF-8 to Windows-1251 (the games' fonts index their glyphs by that code page); a
// character the code page lacks becomes '?'.
std::string Utf8ToCp1251(const std::string& text);

// True if the bytes are valid UTF-8 (Enhanced Edition files are UTF-8).
bool IsValidUtf8(const std::string& text);

// Returns UTF-8: unchanged if already valid UTF-8 (BOM removed), otherwise decoded from Windows-1251.
std::string ToUtf8(const std::string& text);

// Minimal .ltx reader: [section], key = value, ';' comments. Keys keep their order.
// Section inheritance (":parent") and #include are not resolved here.
class Ltx
{
public:
    using Section = std::vector<std::pair<std::string, std::string>>;

    explicit Ltx(const std::string& text);

    const Section* Find(const std::string& section) const;
    const std::map<std::string, Section>& Sections() const { return m_sections; }

private:
    std::map<std::string, Section> m_sections;
};

// Escapes a UTF-8 string for a JSON string literal (without the quotes).
std::string JsonEscape(const std::string& utf8);
} // namespace noolith
