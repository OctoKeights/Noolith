#pragma once

// X-Ray's CInifile (OpenXRay xrCore/xr_ini.cpp): the same parsing (comments, #include with
// wildcards, [section]:parent inheritance, quoted values over several lines) and the same order of
// lines (sorted by name, as r_line and line_count see them). The one reader of the games' .ltx
// configs, for the script engine and the game alike. Plain C++, no Unreal.

#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace noolith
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
        NOOLITH_DATA_API const Item* Find(const std::string& line) const;
    };

    // Reads a file's text; false if there is none.
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;
    // The files in a folder matching a wildcard ("*.ltx"), names only, as X-Ray's FS.file_list.
    using ListFilesFn = std::function<std::vector<std::string>(const std::string& folder, const std::string& mask)>;

    Ini() = default;
    // Loads a file (a missing file gives an empty ini, as X-Ray). Paths use '/' or '\\'.
    NOOLITH_DATA_API Ini(const std::string& file, const ReadFileFn& read, const ListFilesFn& list);
    // Parses text, with #includes relative to folder.
    NOOLITH_DATA_API Ini(const std::string& text, const std::string& folder, const ReadFileFn& read, const ListFilesFn& list);

    const std::string& FileName() const { return fileName; }
    NOOLITH_DATA_API bool SectionExist(const std::string& section) const;
    NOOLITH_DATA_API bool LineExist(const std::string& section, const std::string& line) const;
    // nullptr if the section doesn't exist.
    NOOLITH_DATA_API const Section* FindSection(const std::string& section) const;
    NOOLITH_DATA_API uint32_t LineCount(const std::string& section) const;
    uint32_t SectionCount() const { return static_cast<uint32_t>(sections.size()); }
    const std::vector<std::unique_ptr<Section>>& Sections() const { return sections; }

    // The value, or nullptr if the line is missing or has no value.
    NOOLITH_DATA_API const std::string* ReadString(const std::string& section, const std::string& line) const;
    // r_line: the line by index (in name order); false past the end.
    NOOLITH_DATA_API bool ReadLine(const std::string& section, int index, const Item*& item) const;

    NOOLITH_DATA_API void WriteString(const std::string& section, const std::string& line, const std::string& value);
    NOOLITH_DATA_API void RemoveLine(const std::string& section, const std::string& line);

    NOOLITH_DATA_API static bool IsBool(const std::string& value); // on, yes, true, 1
    NOOLITH_DATA_API static std::string Lower(std::string text);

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
NOOLITH_DATA_API uint32_t ItemCount(const std::string& list, char separator = ',');
NOOLITH_DATA_API std::string GetItem(const std::string& list, uint32_t index, char separator = ',');

// File access for an Ini on disk (UTF-8 paths, '/' or '\\'): the file's text, and the names of the
// files in a folder matching a wildcard (case-insensitively, as the games' file names).
NOOLITH_DATA_API bool IniReadDiskFile(const std::string& path, std::string& text);
NOOLITH_DATA_API std::vector<std::string> IniListDiskFiles(const std::string& folder, const std::string& mask);
// An ini file on disk ("<configs>/system.ltx"), read with the two above.
NOOLITH_DATA_API Ini LoadIniFile(const std::string& path);
} // namespace noolith
