#pragma once

// X-Ray's CObjectFactory (OpenXRay xrServerEntities/object_factory*.cpp) as far as the scripts see
// it: the engine's classes, the script classes the class registrators add, and the clsid table
// (each class's index in clsid order).

#include "LuaInclude.h"

#include <cstdint>
#include <string>
#include <vector>

namespace noolith::script
{
class Engine;

uint64_t MakeClsid(const std::string& text); // TEXT2CLSID: 8 characters, padded with spaces
std::string ClsidText(uint64_t clsid);

class ObjectFactory
{
public:
    struct Item
    {
        uint64_t clsid = 0;
        std::string scriptClsid; // "stalker", "script_stalker"
        std::string clientClass, serverClass; // script classes only ("se_stalker.se_stalker")
        luabind::object client, server;       // script classes only
        bool script = false;
    };

    explicit ObjectFactory(Engine& engine);

    // object_factory:register (client class, server class, clsid, script clsid) and (class, clsid, script clsid).
    void RegisterScriptClass(const char* clientClass, const char* serverClass, const char* clsid, const char* scriptClsid);
    void RegisterScriptClass(const char* unknownClass, const char* clsid, const char* scriptClsid);

    // CObjectFactory::register_script: the clsid table for the scripts.
    void ExportClsid();

    // The script clsid (index in clsid order) of a class id; -1 if unknown.
    int ScriptClsid(uint64_t clsid) const;
    const Item* Find(uint64_t clsid) const;
    const std::vector<Item>& Items() const;

private:
    void Actualize() const;

    Engine& engine;
    mutable std::vector<Item> items;
    mutable bool actual = false;
};
} // namespace noolith::script
