#pragma once

// A small JSON reader for the files the converter writes itself (manifest.json, models.json, ...),
// so a later run can merge into them. Each value remembers where it is in the source text, which
// lets entries be copied over unchanged.

#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <optional>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

namespace noolith
{
struct JsonMember;

struct JsonValue
{
    enum class Type
    {
        Null,
        Bool,
        Number,
        String,
        Array,
        Object
    };
    Type type = Type::Null;
    bool boolean = false;
    double number = 0;
    std::string string;
    std::vector<JsonValue> array;
    std::vector<JsonMember> object; // in file order
    std::size_t begin = 0, end = 0; // [begin, end) in the parsed text

    const JsonValue* Find(const std::string& key) const;
    std::string StringOr(const std::string& key, const std::string& fallback = {}) const;
    double NumberOr(const std::string& key, double fallback = 0) const;
    bool BoolOr(const std::string& key, bool fallback = false) const;
};

struct JsonMember
{
    std::string name;
    JsonValue value;
};

inline const JsonValue* JsonValue::Find(const std::string& key) const
{
    for (const JsonMember& m : object)
        if (m.name == key)
            return &m.value;
    return nullptr;
}
inline std::string JsonValue::StringOr(const std::string& key, const std::string& fallback) const
{
    const JsonValue* v = Find(key);
    return v && v->type == Type::String ? v->string : fallback;
}
inline double JsonValue::NumberOr(const std::string& key, double fallback) const
{
    const JsonValue* v = Find(key);
    return v && v->type == Type::Number ? v->number : fallback;
}
inline bool JsonValue::BoolOr(const std::string& key, bool fallback) const
{
    const JsonValue* v = Find(key);
    return v && v->type == Type::Bool ? v->boolean : fallback;
}

namespace json_detail
{
class Parser
{
public:
    explicit Parser(const std::string& text) : m_text(text) {}

    bool Parse(JsonValue& out)
    {
        if (!Value(out, 0))
            return false;
        Space();
        return m_pos == m_text.size();
    }

private:
    void Space()
    {
        while (m_pos < m_text.size() && (m_text[m_pos] == ' ' || m_text[m_pos] == '\t' || m_text[m_pos] == '\n' || m_text[m_pos] == '\r'))
            ++m_pos;
    }
    bool Literal(const char* word)
    {
        const std::string w(word);
        if (m_text.compare(m_pos, w.size(), w) != 0)
            return false;
        m_pos += w.size();
        return true;
    }
    static void AppendUtf8(std::string& out, std::uint32_t cp)
    {
        if (cp < 0x80)
            out += static_cast<char>(cp);
        else if (cp < 0x800)
        {
            out += static_cast<char>(0xC0 | (cp >> 6));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
        else if (cp < 0x10000)
        {
            out += static_cast<char>(0xE0 | (cp >> 12));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
        else
        {
            out += static_cast<char>(0xF0 | (cp >> 18));
            out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
    }
    bool Hex4(std::uint32_t& v)
    {
        if (m_pos + 4 > m_text.size())
            return false;
        v = 0;
        for (int i = 0; i < 4; ++i)
        {
            const char c = m_text[m_pos++];
            v <<= 4;
            if (c >= '0' && c <= '9') v |= static_cast<std::uint32_t>(c - '0');
            else if (c >= 'a' && c <= 'f') v |= static_cast<std::uint32_t>(c - 'a' + 10);
            else if (c >= 'A' && c <= 'F') v |= static_cast<std::uint32_t>(c - 'A' + 10);
            else return false;
        }
        return true;
    }
    bool String(std::string& out)
    {
        if (m_pos >= m_text.size() || m_text[m_pos] != '"')
            return false;
        ++m_pos;
        while (m_pos < m_text.size())
        {
            const char c = m_text[m_pos++];
            if (c == '"')
                return true;
            if (c != '\\')
            {
                out += c;
                continue;
            }
            if (m_pos >= m_text.size())
                return false;
            switch (m_text[m_pos++])
            {
            case '"': out += '"'; break;
            case '\\': out += '\\'; break;
            case '/': out += '/'; break;
            case 'b': out += '\b'; break;
            case 'f': out += '\f'; break;
            case 'n': out += '\n'; break;
            case 'r': out += '\r'; break;
            case 't': out += '\t'; break;
            case 'u':
            {
                std::uint32_t cp = 0;
                if (!Hex4(cp))
                    return false;
                if (cp >= 0xD800 && cp < 0xDC00 && m_text.compare(m_pos, 2, "\\u") == 0)
                {
                    m_pos += 2;
                    std::uint32_t low = 0;
                    if (!Hex4(low) || low < 0xDC00 || low >= 0xE000)
                        return false;
                    cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                }
                AppendUtf8(out, cp);
                break;
            }
            default: return false;
            }
        }
        return false;
    }
    bool Value(JsonValue& v, int depth)
    {
        if (depth > 64)
            return false;
        Space();
        v.begin = m_pos;
        if (m_pos >= m_text.size())
            return false;
        const char c = m_text[m_pos];
        bool ok = false;
        if (c == '{')
        {
            v.type = JsonValue::Type::Object;
            ++m_pos;
            Space();
            if (m_pos < m_text.size() && m_text[m_pos] == '}')
            {
                ++m_pos;
                ok = true;
            }
            else
                while (true)
                {
                    Space();
                    std::string key;
                    if (!String(key))
                        return false;
                    Space();
                    if (m_pos >= m_text.size() || m_text[m_pos++] != ':')
                        return false;
                    JsonValue member;
                    if (!Value(member, depth + 1))
                        return false;
                    v.object.push_back({std::move(key), std::move(member)});
                    Space();
                    if (m_pos < m_text.size() && m_text[m_pos] == ',')
                    {
                        ++m_pos;
                        continue;
                    }
                    ok = m_pos < m_text.size() && m_text[m_pos++] == '}';
                    break;
                }
        }
        else if (c == '[')
        {
            v.type = JsonValue::Type::Array;
            ++m_pos;
            Space();
            if (m_pos < m_text.size() && m_text[m_pos] == ']')
            {
                ++m_pos;
                ok = true;
            }
            else
                while (true)
                {
                    JsonValue item;
                    if (!Value(item, depth + 1))
                        return false;
                    v.array.push_back(std::move(item));
                    Space();
                    if (m_pos < m_text.size() && m_text[m_pos] == ',')
                    {
                        ++m_pos;
                        continue;
                    }
                    ok = m_pos < m_text.size() && m_text[m_pos++] == ']';
                    break;
                }
        }
        else if (c == '"')
        {
            v.type = JsonValue::Type::String;
            ok = String(v.string);
        }
        else if (c == 't' || c == 'f')
        {
            v.type = JsonValue::Type::Bool;
            v.boolean = c == 't';
            ok = Literal(c == 't' ? "true" : "false");
        }
        else if (c == 'n')
        {
            ok = Literal("null");
        }
        else
        {
            const char* start = m_text.c_str() + m_pos;
            char* stop = nullptr;
            v.type = JsonValue::Type::Number;
            v.number = std::strtod(start, &stop);
            ok = stop != start;
            m_pos += static_cast<std::size_t>(stop - start);
        }
        v.end = m_pos;
        return ok;
    }

    const std::string& m_text;
    std::size_t m_pos = 0;
};
} // namespace json_detail

// Parses text; nothing if it isn't valid JSON.
inline std::optional<JsonValue> ParseJson(const std::string& text)
{
    JsonValue v;
    json_detail::Parser parser(text);
    if (!parser.Parse(v))
        return std::nullopt;
    return v;
}

// Reads a whole file as text; empty if it can't be read.
inline std::string ReadTextFile(const std::filesystem::path& path)
{
    std::ifstream f(path, std::ios::binary);
    if (!f)
        return {};
    std::ostringstream ss;
    ss << f.rdbuf();
    return ss.str();
}

// For a run limited to some files: adds to `entries` the members of object `member` in the index
// file `path` that this run didn't make, as their JSON text, if that file is in the same format and
// version (a file in an older layout is left out, not mixed in).
inline void MergeIndexEntries(const std::filesystem::path& path, const char* format, double version, const char* member,
    std::map<std::string, std::string>& entries)
{
    const std::string text = ReadTextFile(path);
    if (text.empty())
        return;
    const std::optional<JsonValue> root = ParseJson(text);
    if (!root || root->type != JsonValue::Type::Object || root->StringOr("format") != format ||
        root->NumberOr("version", -1) != version)
        return;
    const JsonValue* items = root->Find(member);
    if (!items || items->type != JsonValue::Type::Object)
        return;
    for (const JsonMember& m : items->object)
        entries.emplace(m.name, text.substr(m.value.begin, m.value.end - m.value.begin)); // keeps this run's entries
}
} // namespace noolith
