// The C++ half of the Rust rewrite's parity check: prints what this library makes of a game
// file in a plain form. Rust/noolith-parity prints the same from the Rust port, and
// Rust/parity.sh compares the two over a converted game. See docs/RUST_REWRITE.md.
//
//   NoolithParityDump ini <file.ltx>      every section and line of an ini loaded from that file
//   NoolithParityDump archive <file.db>   an archive's header and file table, and every file read:
//                                         the CRC of what came out and whether it's the table's
//   NoolithParityDump text <file>         a text file through the encodings (to UTF-8, to
//                                         Windows-1251 and back) and the converter's minimal
//                                         ltx reader
//   NoolithParityDump json <file.json>    the JSON reader's tree for the file
//   NoolithParityDump vfs <install>       what the install is, its archives in mount order, and
//                                         every file of its virtual file system: where it comes
//                                         from and the CRC of what reading it gives

#include "NoolithData/Archive.h"
#include "NoolithData/Compression.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Json.h"
#include "NoolithData/Paths.h"
#include "NoolithData/Text.h"
#include "NoolithData/VirtualFileSystem.h"

#include <cstdio>
#include <cstring>
#include <exception>
#include <string>

namespace
{
void Escape(const std::string& text, std::string& out)
{
    for (const char c : text)
    {
        if (c == '\r')
            out += "\\r";
        else if (c == '\n')
            out += "\\n";
        else if (c == '\\')
            out += "\\\\";
        else
            out += c;
    }
}

std::string DumpIni(const std::string& path)
{
    const noolith::Ini ini = noolith::LoadIniFile(path);
    std::string out = "sections " + std::to_string(ini.SectionCount()) + "\n";
    for (const auto& section : ini.Sections())
    {
        out += '[';
        Escape(section->name, out);
        out += "] " + std::to_string(section->data.size()) + "\n";
        for (const noolith::Ini::Item& item : section->data)
        {
            Escape(item.name, out);
            if (item.hasValue)
            {
                out += '=';
                Escape(item.value, out);
            }
            out += '\n';
        }
    }
    return out;
}
std::string DumpArchive(const std::string& path)
{
    std::string out;
    try
    {
        const noolith::Archive archive(path);
        out += std::string("encoding ") + noolith::ToString(archive.Encoding()) + "\n";
        out += "header ";
        Escape(archive.HeaderText(), out);
        out += "\nentry_point ";
        Escape(archive.EntryPoint(), out);
        out += std::string("\nauto_load ") + (archive.AutoLoad() ? "1" : "0") + "\n";
        out += "entries " + std::to_string(archive.Entries().size()) + "\n";
        char line[96];
        for (const noolith::ArchiveEntry& entry : archive.Entries())
        {
            Escape(entry.name, out);
            std::snprintf(line, sizeof(line), "\t%u\t%u\t%08x\t%u\t", entry.sizeReal, entry.sizeCompressed, entry.crc, entry.offset);
            out += line;
            try
            {
                bool matches = false;
                const noolith::Bytes data = archive.Read(entry, &matches);
                std::snprintf(line, sizeof(line), "%08x %d\n", noolith::Crc32(data.data(), data.size()), matches ? 1 : 0);
                out += line;
            }
            catch (const std::exception&)
            {
                out += "unreadable\n";
            }
        }
    }
    catch (const std::exception&)
    {
        out += "cannot be opened\n";
    }
    return out;
}
std::string Crc(const std::string& text)
{
    char line[16];
    std::snprintf(line, sizeof(line), "%08x", noolith::Crc32(reinterpret_cast<const std::uint8_t*>(text.data()), text.size()));
    return line;
}

std::string DumpText(const std::string& path)
{
    using namespace noolith;
    const std::string raw = ReadTextFile(PathFromUtf8(path));
    const std::string utf8 = ToUtf8(raw);
    const std::string cp1251 = Utf8ToCp1251(utf8);
    std::string out = std::string("valid ") + (IsValidUtf8(raw) ? "1" : "0") + "\n";
    out += "utf8 " + std::to_string(utf8.size()) + " " + Crc(utf8) + "\n";
    out += "cp1251 " + std::to_string(cp1251.size()) + " " + Crc(cp1251) + "\n";
    out += "back " + Crc(Cp1251ToUtf8(cp1251)) + "\n";
    out += "escaped " + Crc(JsonEscape(utf8)) + "\n";
    const Ltx ltx(utf8);
    out += "sections " + std::to_string(ltx.Sections().size()) + "\n";
    for (const auto& [name, section] : ltx.Sections())
    {
        out += '[';
        Escape(name, out);
        out += "] " + std::to_string(section.size()) + "\n";
        for (const auto& [key, value] : section)
        {
            Escape(key, out);
            out += '=';
            Escape(value, out);
            out += '\n';
        }
    }
    return out;
}

void DumpJsonValue(const noolith::JsonValue& value, int depth, std::string& out)
{
    using Type = noolith::JsonValue::Type;
    out.append(static_cast<std::size_t>(depth), ' ');
    out += std::to_string(value.begin) + "-" + std::to_string(value.end) + " ";
    switch (value.type)
    {
    case Type::Null: out += "null\n"; break;
    case Type::Bool: out += value.boolean ? "true\n" : "false\n"; break;
    case Type::Number:
    {
        std::uint64_t bits;
        std::memcpy(&bits, &value.number, sizeof bits);
        char line[32];
        std::snprintf(line, sizeof(line), "number %016llx\n", static_cast<unsigned long long>(bits));
        out += line;
        break;
    }
    case Type::String:
        out += "string ";
        Escape(value.string, out);
        out += '\n';
        break;
    case Type::Array:
        out += "array " + std::to_string(value.array.size()) + "\n";
        for (const noolith::JsonValue& item : value.array)
            DumpJsonValue(item, depth + 1, out);
        break;
    case Type::Object:
        out += "object " + std::to_string(value.object.size()) + "\n";
        for (const noolith::JsonMember& member : value.object)
        {
            out.append(static_cast<std::size_t>(depth + 1), ' ');
            Escape(member.name, out);
            out += ":\n";
            DumpJsonValue(member.value, depth + 2, out);
        }
        break;
    }
}

std::string DumpJson(const std::string& path)
{
    const auto root = noolith::ParseJson(noolith::ReadTextFile(noolith::PathFromUtf8(path)));
    if (!root)
        return "not JSON\n";
    std::string out;
    DumpJsonValue(*root, 0, out);
    return out;
}

std::string DumpVfs(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    auto relative = [&](const std::filesystem::path& path) { return PathToUtf8(path.lexically_relative(install->root)); };
    std::string out = "install " + InstallName(*install) + "\n";
    out += std::string("game ") + ToString(install->game) + " (" + ToShortString(install->game) + ")\n";
    out += std::string("edition ") + ToString(install->edition) + "\n";
    out += std::string("store ") + ToString(install->store) + "\n";
    out += "patch " + install->patch + "\n";
    out += "fsgame " + relative(install->fsgame) + "\n";
    out += "gamedata " + relative(VirtualFileSystem::GameDataFolder(*install)) + "\n";
    const auto order = VirtualFileSystem::ArchivesInMountOrder(*install);
    out += "mount order " + std::to_string(order.size()) + "\n";
    for (const auto& path : order)
        out += relative(path) + "\n";
    try
    {
        const VirtualFileSystem vfs(*install);
        out += "archives " + std::to_string(vfs.Archives().size()) + "\n";
        for (const auto& archive : vfs.Archives())
            out += relative(archive->Path()) + "\n";
        out += "warnings " + std::to_string(vfs.Warnings().size()) + "\n";
        for (const std::string& warning : vfs.Warnings())
            out += warning + "\n";
        out += "files " + std::to_string(vfs.Files().size()) + "\n";
        char line[64];
        for (const auto& [path, file] : vfs.Files())
        {
            Escape(path, out);
            out += "\t" + std::to_string(file.size) + "\t";
            out += file.archive ? relative(file.archive->Path()) : "loose " + relative(file.loosePath);
            try
            {
                const Bytes data = vfs.Read(file);
                std::snprintf(line, sizeof(line), "\t%08x\n", Crc32(data.data(), data.size()));
                out += line;
            }
            catch (const std::exception&)
            {
                out += "\tunreadable\n";
            }
        }
        const auto mismatches = vfs.CrcMismatches();
        out += "crc mismatches " + std::to_string(mismatches.size()) + "\n";
        for (const std::string& path : mismatches)
        {
            Escape(path, out);
            out += "\n";
        }
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    out += "fingerprint " + VirtualFileSystem::SourceFingerprint(*install) + "\n";
    return out;
}
} // namespace

int main(int argc, char** argv)
{
    const std::string what = argc > 1 ? argv[1] : "";
    std::string out;
    if (what == "ini" && argc > 2)
        out = DumpIni(argv[2]);
    else if (what == "archive" && argc > 2)
        out = DumpArchive(argv[2]);
    else if (what == "text" && argc > 2)
        out = DumpText(argv[2]);
    else if (what == "json" && argc > 2)
        out = DumpJson(argv[2]);
    else if (what == "vfs" && argc > 2)
        out = DumpVfs(argv[2]);
    else
    {
        std::fprintf(stderr, "usage: NoolithParityDump ini <file.ltx> | archive <file.db> | text <file> | json <file.json> | vfs <install folder>\n");
        return 2;
    }
    std::fwrite(out.data(), 1, out.size(), stdout);
    return 0;
}
