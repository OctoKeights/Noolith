// The header from C++, used as the Unreal modules use it (NoolithTorch.cpp): a config parsed
// from text with its includes on disk, read through noolith_str and a unique_ptr.
#include "noolith.h"

#include <cstdio>
#include <memory>
#include <string>

static bool Read(const NoolithIni* Def, const std::string& Key, std::string& Out)
{
    NoolithStr Value;
    if (!noolith_ini_read_string(Def, noolith_str("torch_definition"), noolith_str(Key), &Value))
    {
        return false;
    }
    Out.assign(Value.data, Value.size);
    return true;
}

int main(int argc, char** argv)
{
    if (argc != 3)
    {
        return 2;
    }
    const std::string Text = argv[1];
    const std::string Folder = argv[2];
    const std::unique_ptr<NoolithIni, decltype(&noolith_ini_free)> Def(noolith_ini_parse(noolith_str(Text), noolith_str(Folder), nullptr), &noolith_ini_free);
    if (!Def || !noolith_ini_section_exist(Def.get(), noolith_str("torch_definition")))
    {
        std::printf("no definition\n");
        return 0;
    }
    for (const char* Key : {"color_r2", "color", "range", "spot_texture", "missing"})
    {
        std::string Value;
        if (Read(Def.get(), Key, Value))
        {
            std::printf("%s = %s\n", Key, Value.c_str());
        }
        else
        {
            std::printf("%s: none\n", Key);
        }
    }
    return 0;
}
