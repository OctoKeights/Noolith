// The C++ half of the Rust rewrite's parity check: prints what this library makes of a game
// file in a plain form. Rust/noolith-parity prints the same from the Rust port, and
// Rust/parity.sh compares the two over a converted game. See docs/RUST_REWRITE.md.
//
//   NoolithParityDump ini <file.ltx>      every section and line of an ini loaded from that file

#include "NoolithData/Ini.h"

#include <cstdio>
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
} // namespace

int main(int argc, char** argv)
{
    const std::string what = argc > 1 ? argv[1] : "";
    std::string out;
    if (what == "ini" && argc > 2)
        out = DumpIni(argv[2]);
    else
    {
        std::fprintf(stderr, "usage: NoolithParityDump ini <file.ltx>\n");
        return 2;
    }
    std::fwrite(out.data(), 1, out.size(), stdout);
    return 0;
}
