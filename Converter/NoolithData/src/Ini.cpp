#include "NoolithData/Ini.h"

#include "NoolithData/Paths.h"
#include "NoolithData/VirtualFileSystem.h"

#include <algorithm>
#include <cctype>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <system_error>

namespace noolith
{
namespace
{
std::string Trim(const std::string& s)
{
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a])))
        ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1])))
        --b;
    return s.substr(a, b - a);
}

// X-Ray's _parse: whitespace outside quotes is dropped; true if a quote is left open.
bool Parse(std::string& dest, const std::string& src)
{
    bool inside = false;
    dest.clear();
    for (size_t i = 0; i < src.size();)
    {
        const unsigned char c = static_cast<unsigned char>(src[i]);
        if (std::isspace(c))
        {
            if (inside)
            {
                dest += src[i++];
                continue;
            }
            while (i < src.size() && std::isspace(static_cast<unsigned char>(src[i])))
                ++i;
            continue;
        }
        if (c == '"')
            inside = !inside;
        dest += src[i++];
    }
    return inside;
}

std::string Normalize(std::string path)
{
    std::replace(path.begin(), path.end(), '\\', '/');
    return path;
}

std::string FolderOf(const std::string& path)
{
    const size_t slash = path.find_last_of('/');
    return slash == std::string::npos ? std::string() : path.substr(0, slash + 1);
}

// IReader::r_string: one line, the line break skipped.
bool NextLine(const std::string& text, size_t& pos, std::string& line)
{
    if (pos >= text.size())
        return false;
    const size_t end = text.find_first_of("\r\n", pos);
    if (end == std::string::npos)
    {
        line = text.substr(pos);
        pos = text.size();
        return true;
    }
    line = text.substr(pos, end - pos);
    pos = end;
    if (pos < text.size() && text[pos] == '\r')
        ++pos;
    if (pos < text.size() && text[pos] == '\n')
        ++pos;
    return true;
}

bool ItemLess(const Ini::Item& item, const std::string& name) { return item.name < name; }
} // namespace

std::string Ini::Lower(std::string text)
{
    std::transform(text.begin(), text.end(), text.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return text;
}

bool Ini::IsBool(const std::string& value)
{
    const std::string v = Lower(value.substr(0, 7));
    return v == "on" || v == "yes" || v == "true" || v == "1";
}

const Ini::Item* Ini::Section::Find(const std::string& line) const
{
    auto it = std::lower_bound(data.begin(), data.end(), line, ItemLess);
    return it != data.end() && it->name == line ? &*it : nullptr;
}

Ini::Ini(const std::string& file, const ReadFileFn& read, const ListFilesFn& list) : fileName(Normalize(file)), readFile(read), listFiles(list)
{
    std::string text;
    if (readFile && readFile(fileName, text))
        Load(text, FolderOf(fileName));
}

Ini::Ini(const std::string& text, const std::string& folder, const ReadFileFn& read, const ListFilesFn& list) : readFile(read), listFiles(list)
{
    std::string f = Normalize(folder);
    if (!f.empty() && f.back() != '/')
        f += '/';
    Load(text, f);
}

Ini::Section* Ini::FindMutable(const std::string& name) const
{
    const std::string key = Lower(name);
    auto it = std::lower_bound(sections.begin(), sections.end(), key,
        [](const std::unique_ptr<Section>& s, const std::string& n) { return s->name < n; });
    return it != sections.end() && (*it)->name == key ? it->get() : nullptr;
}

const Ini::Section* Ini::FindSection(const std::string& section) const { return FindMutable(section); }
bool Ini::SectionExist(const std::string& section) const { return FindMutable(section) != nullptr; }

bool Ini::LineExist(const std::string& section, const std::string& line) const
{
    const Section* s = FindMutable(section);
    return s && s->Find(line);
}

uint32_t Ini::LineCount(const std::string& section) const
{
    const Section* s = FindMutable(section);
    return s ? static_cast<uint32_t>(s->data.size()) : 0;
}

const std::string* Ini::ReadString(const std::string& section, const std::string& line) const
{
    const Section* s = FindMutable(section);
    const Item* item = s ? s->Find(line) : nullptr;
    return item && item->hasValue ? &item->value : nullptr;
}

bool Ini::ReadLine(const std::string& section, int index, const Item*& item) const
{
    const Section* s = FindMutable(section);
    if (!s || index < 0 || index >= static_cast<int>(s->data.size()))
        return false;
    item = &s->data[static_cast<size_t>(index)];
    return true;
}

void Ini::WriteString(const std::string& section, const std::string& line, const std::string& value)
{
    Section* s = FindMutable(section);
    if (!s)
    {
        auto created = std::make_unique<Section>();
        created->name = Lower(section);
        s = created.get();
        InsertSection(std::move(created));
    }
    auto it = std::lower_bound(s->data.begin(), s->data.end(), line, ItemLess);
    if (it != s->data.end() && it->name == line)
    {
        it->value = value;
        it->hasValue = !value.empty();
    }
    else
        s->data.insert(it, Item{line, value, !value.empty()});
}

void Ini::RemoveLine(const std::string& section, const std::string& line)
{
    if (Section* s = FindMutable(section))
    {
        auto it = std::lower_bound(s->data.begin(), s->data.end(), line, ItemLess);
        if (it != s->data.end() && it->name == line)
            s->data.erase(it);
    }
}

void Ini::InsertSection(std::unique_ptr<Section> section)
{
    auto it = std::lower_bound(sections.begin(), sections.end(), section->name,
        [](const std::unique_ptr<Section>& s, const std::string& n) { return s->name < n; });
    if (it != sections.end() && (*it)->name == section->name)
        return; // X-Ray stops with "Duplicate section"; the first one is kept here
    sections.insert(it, std::move(section));
}

void Ini::Load(const std::string& text, const std::string& folder)
{
    auto insertItem = [](Section& target, const Item& item) {
        auto it = std::lower_bound(target.data.begin(), target.data.end(), item.name, ItemLess);
        if (it != target.data.end() && it->name == item.name)
            *it = item;
        else
            target.data.insert(it, item);
    };

    std::unique_ptr<Section> current;
    size_t pos = 0;
    std::string raw;
    while (NextLine(text, pos, raw))
    {
        std::string str = Trim(raw);

        // Comments: ';' or "//", unless inside a quoted value.
        size_t comm = str.find(';');
        const size_t comm1 = str.find("//");
        if (comm1 != std::string::npos && (comm == std::string::npos || comm1 < comm))
            comm = comm1;
        if (comm != std::string::npos)
        {
            bool inQuote = false;
            const size_t q1 = str.find('"');
            if (q1 != std::string::npos && q1 < comm)
            {
                const size_t q2 = str.find('"', q1 + 1);
                if (q2 != std::string::npos && q2 > comm)
                    inQuote = true;
            }
            if (!inQuote)
                str.resize(comm);
        }

        if (!str.empty() && str[0] == '#' && str.find("#include") != std::string::npos)
        {
            const size_t a = str.find('"');
            const size_t b = a == std::string::npos ? a : str.find('"', a + 1);
            if (b == std::string::npos)
                continue;
            const std::string incName = Normalize(str.substr(a + 1, b - a - 1));
            const std::string full = folder + incName;
            const std::string incFolder = FolderOf(full);
            auto loadFile = [&](const std::string& path) {
                std::string incText;
                if (readFile && readFile(path, incText))
                    Load(incText, FolderOf(path));
            };
            if (incName.find('*') != std::string::npos)
            {
                if (listFiles)
                {
                    std::vector<std::string> names = listFiles(incFolder, incName.substr(incName.find_last_of('/') + 1));
                    std::sort(names.begin(), names.end());
                    for (const std::string& n : names)
                        loadFile(incFolder + n);
                }
            }
            else
                loadFile(full);
        }
        else if (!str.empty() && str[0] == '[')
        {
            if (current)
                InsertSection(std::move(current));
            current = std::make_unique<Section>();
            const size_t close = str.find(']');
            if (close == std::string::npos)
                continue;
            current->name = Lower(str.substr(1, close - 1));
            const size_t inherit = str.find("]:");
            if (inherit != std::string::npos)
            {
                const std::string parents = str.substr(inherit + 2);
                const uint32_t n = ItemCount(parents);
                for (uint32_t k = 0; k < n; ++k)
                    if (const Section* parent = FindMutable(GetItem(parents, k)))
                        for (const Item& item : parent->data)
                            insertItem(*current, item);
            }
        }
        else if (current)
        {
            Item item;
            std::string value;
            const size_t eq = str.find('=');
            if (eq != std::string::npos)
            {
                item.name = Trim(str.substr(0, eq));
                std::string valueRaw = str.substr(eq + 1);
                bool inside = Parse(value, valueRaw);
                if (inside)
                {
                    // A quoted value over several lines.
                    const std::string first = value;
                    const size_t start = pos;
                    bool bad = false;
                    std::string add;
                    while (inside)
                    {
                        valueRaw += "\r\n";
                        if (!NextLine(text, pos, add))
                        {
                            bad = true;
                            break;
                        }
                        const size_t open = add.find('[');
                        if (open != std::string::npos && add.find(']', open) != std::string::npos)
                        {
                            bad = true;
                            break;
                        }
                        valueRaw += add;
                        inside = Parse(value, valueRaw);
                    }
                    if (bad)
                    {
                        value = first;
                        value.erase(std::remove(value.begin(), value.end(), '"'), value.end());
                        pos = start;
                    }
                }
            }
            else
                item.name = Trim(str);
            item.value = value;
            item.hasValue = !value.empty();
            if (!item.name.empty())
                insertItem(*current, item);
        }
    }
    if (current)
        InsertSection(std::move(current));
}

uint32_t ItemCount(const std::string& list, char separator)
{
    if (list.empty())
        return 0;
    uint32_t count = 0;
    size_t start = 0;
    while (true)
    {
        const size_t sep = list.find(separator, start);
        if (sep == std::string::npos)
        {
            if (start < list.size())
                ++count;
            break;
        }
        ++count;
        start = sep + 1;
    }
    return count;
}

std::string GetItem(const std::string& list, uint32_t index, char separator)
{
    size_t start = 0;
    for (uint32_t i = 0; i < index; ++i)
    {
        const size_t sep = list.find(separator, start);
        if (sep == std::string::npos)
            return std::string();
        start = sep + 1;
    }
    const size_t end = list.find(separator, start);
    return Trim(list.substr(start, end == std::string::npos ? std::string::npos : end - start));
}

bool IniReadDiskFile(const std::string& path, std::string& text)
{
    std::ifstream in(PathFromUtf8(path), std::ios::binary);
    if (!in)
        return false;
    text.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

std::vector<std::string> IniListDiskFiles(const std::string& folder, const std::string& mask)
{
    std::vector<std::string> names;
    std::error_code ec;
    for (std::filesystem::directory_iterator it(PathFromUtf8(folder), ec), end; !ec && it != end; it.increment(ec))
    {
        std::error_code fileEc;
        if (!it->is_regular_file(fileEc))
            continue;
        const std::string name = PathToUtf8(it->path().filename());
        if (WildcardMatch(Ini::Lower(mask), Ini::Lower(name)))
            names.push_back(name);
    }
    std::sort(names.begin(), names.end());
    return names;
}

Ini LoadIniFile(const std::string& path) { return Ini(path, &IniReadDiskFile, &IniListDiskFiles); }
} // namespace noolith
