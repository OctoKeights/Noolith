#pragma once

// X-Ray's CInifile (OpenXRay xrCore/xr_ini.cpp) for the script engine: the same parsing (comments,
// #include with wildcards, [section]:parent inheritance, quoted values over several lines) and the
// same order of lines (sorted by name, as r_line and line_count see them). Plain C++, no Unreal.

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace noolith::script
{
class Ini
{
public:
    struct Item
    {
        std::string name;
        std::string value;
        bool hasValue = false; // "name" alone, or "name =" with nothing after it: no value (nil)
    };
    struct Section
    {
        std::string name;
        std::vector<Item> data; // sorted by name
        const Item* Find(const std::string& line) const;
    };

    // Reads a file's text; false if there is none.
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;
    // The files in a folder matching a wildcard ("*.ltx"), names only, as X-Ray's FS.file_list.
    using ListFilesFn = std::function<std::vector<std::string>(const std::string& folder, const std::string& mask)>;

    Ini() = default;
    // Loads a file (a missing file gives an empty ini, as X-Ray). Paths use '/' or '\\'.
    Ini(const std::string& file, const ReadFileFn& read, const ListFilesFn& list);
    // Parses text, with #includes relative to folder.
    Ini(const std::string& text, const std::string& folder, const ReadFileFn& read, const ListFilesFn& list);

    const std::string& FileName() const { return fileName; }
    bool SectionExist(const std::string& section) const;
    bool LineExist(const std::string& section, const std::string& line) const;
    // nullptr if the section doesn't exist.
    const Section* FindSection(const std::string& section) const;
    uint32_t LineCount(const std::string& section) const;
    uint32_t SectionCount() const { return static_cast<uint32_t>(sections.size()); }
    const std::vector<std::unique_ptr<Section>>& Sections() const { return sections; }

    // The value, or nullptr if the line is missing or has no value.
    const std::string* ReadString(const std::string& section, const std::string& line) const;
    // r_line: the line by index (in name order); false past the end.
    bool ReadLine(const std::string& section, int index, const Item*& item) const;

    void WriteString(const std::string& section, const std::string& line, const std::string& value);
    void RemoveLine(const std::string& section, const std::string& line);

    static bool IsBool(const std::string& value); // on, yes, true, 1
    static std::string Lower(std::string text);

private:
    void Load(const std::string& text, const std::string& folder);
    Section* FindMutable(const std::string& section) const;
    void InsertSection(std::unique_ptr<Section> section);

    std::string fileName;
    ReadFileFn readFile;
    ListFilesFn listFiles;
    std::vector<std::unique_ptr<Section>> sections; // sorted by name
};

// X-Ray's _GetItemCount / _GetItem: comma-separated items, trimmed.
uint32_t ItemCount(const std::string& list, char separator = ',');
std::string GetItem(const std::string& list, uint32_t index, char separator = ',');
} // namespace noolith::script
