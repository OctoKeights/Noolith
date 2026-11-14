// The C++ half of the Rust rewrite's parity check: prints what this library makes of a game
// file in a plain form. Rust/noolith-parity prints the same from the Rust port, and
// Rust/parity.sh compares the two over a converted game. See docs/RUST_REWRITE.md.
//
//   NoolithParityDump ini <file.ltx>      every section and line of an ini loaded from that file
//   NoolithParityDump archive <file.db>   an archive's header and file table, and every file read:
//                                         the CRC of what came out and whether it's the table's

#include "NoolithData/Archive.h"
#include "NoolithData/Ini.h"

#include <cstdio>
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
} // namespace

int main(int argc, char** argv)
{
    const std::string what = argc > 1 ? argv[1] : "";
    std::string out;
    if (what == "ini" && argc > 2)
        out = DumpIni(argv[2]);
    else if (what == "archive" && argc > 2)
        out = DumpArchive(argv[2]);
    else
    {
        std::fprintf(stderr, "usage: NoolithParityDump ini <file.ltx> | archive <file.db>\n");
        return 2;
    }
    std::fwrite(out.data(), 1, out.size(), stdout);
    return 0;
}
