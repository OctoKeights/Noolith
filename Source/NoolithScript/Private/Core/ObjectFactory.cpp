#include "Compiler.h"

#include "ObjectFactory.h"

#include "ScriptCore.h"

#include <algorithm>

namespace noolith::script
{
namespace
{
struct EngineClass
{
    const char* clsid;
    const char* script;
};
const EngineClass EngineClasses[] = {
#include "ClsidTable.inc"
};

struct ClsidTable
{
};
} // namespace

uint64_t MakeClsid(const std::string& text)
{
    char buffer[8];
    for (size_t i = 0; i < 8; ++i)
        buffer[i] = i < text.size() ? text[i] : ' ';
    uint64_t id = 0;
    for (char c : buffer)
        id = (id << 8) | static_cast<uint8_t>(c);
    return id;
}

std::string ClsidText(uint64_t clsid)
{
    std::string text(8, ' ');
    for (int i = 7; i >= 0; --i)
    {
        text[static_cast<size_t>(i)] = static_cast<char>(clsid & 0xFF);
        clsid >>= 8;
    }
    while (!text.empty() && text.back() == ' ')
        text.pop_back();
    return text;
}

ObjectFactory::ObjectFactory(Engine& inEngine) : engine(inEngine)
{
    // CObjectFactory::register_classes
    for (const EngineClass& c : EngineClasses)
    {
        Item item;
        item.clsid = MakeClsid(c.clsid);
        item.scriptClsid = c.script;
        items.push_back(std::move(item));
    }
}

void ObjectFactory::Actualize() const
{
    if (actual)
        return;
    actual = true;
    std::stable_sort(items.begin(), items.end(), [](const Item& a, const Item& b) { return a.clsid < b.clsid; });
}

void ObjectFactory::RegisterScriptClass(const char* clientClass, const char* serverClass, const char* clsid, const char* scriptClsid)
{
    lua_State* L = engine.State();
    const int top = lua_gettop(L);
    int index = 0;
    Item item;
    if (!engine.FunctionObject(clientClass ? clientClass : "", LUA_TUSERDATA, index))
    {
        engine.Log(LogLevel::Error, std::string("Cannot register class ") + (clientClass ? clientClass : "?"));
        lua_settop(L, top);
        return;
    }
    item.client = luabind::object(luabind::from_stack(L, index));
    if (!engine.FunctionObject(serverClass ? serverClass : "", LUA_TUSERDATA, index))
    {
        engine.Log(LogLevel::Error, std::string("Cannot register class ") + (serverClass ? serverClass : "?"));
        lua_settop(L, top);
        return;
    }
    item.server = luabind::object(luabind::from_stack(L, index));
    lua_settop(L, top);
    item.clsid = MakeClsid(clsid ? clsid : "");
    item.scriptClsid = scriptClsid ? scriptClsid : "";
    item.clientClass = clientClass;
    item.serverClass = serverClass;
    item.script = true;
    items.push_back(std::move(item));
    actual = false;
}

void ObjectFactory::RegisterScriptClass(const char* unknownClass, const char* clsid, const char* scriptClsid)
{
    lua_State* L = engine.State();
    const int top = lua_gettop(L);
    int index = 0;
    if (!engine.FunctionObject(unknownClass ? unknownClass : "", LUA_TUSERDATA, index))
    {
        engine.Log(LogLevel::Error, std::string("Cannot register class ") + (unknownClass ? unknownClass : "?"));
        lua_settop(L, top);
        return;
    }
    Item item;
    item.client = item.server = luabind::object(luabind::from_stack(L, index));
    lua_settop(L, top);
    item.clsid = MakeClsid(clsid ? clsid : "");
    item.scriptClsid = scriptClsid ? scriptClsid : "";
    item.clientClass = item.serverClass = unknownClass;
    item.script = true;
    items.push_back(std::move(item));
    actual = false;
}

void ObjectFactory::ExportClsid()
{
    // CObjectFactory::register_script: class "clsid" with each class's index in clsid order.
    Actualize();
    luabind::class_<ClsidTable> table("clsid");
    for (size_t i = 0; i < items.size(); ++i)
        table.enum_("_clsid")[luabind::value(engine.Keep(items[i].scriptClsid), static_cast<int>(i))];
    luabind::module(engine.State())[table];
}

int ObjectFactory::ScriptClsid(uint64_t clsid) const
{
    Actualize();
    auto it = std::lower_bound(items.begin(), items.end(), clsid, [](const Item& item, uint64_t id) { return item.clsid < id; });
    return it != items.end() && it->clsid == clsid ? static_cast<int>(it - items.begin()) : -1;
}

const ObjectFactory::Item* ObjectFactory::Find(uint64_t clsid) const
{
    const int index = ScriptClsid(clsid);
    return index < 0 ? nullptr : &items[static_cast<size_t>(index)];
}

const std::vector<ObjectFactory::Item>& ObjectFactory::Items() const
{
    Actualize();
    return items;
}

void ExportFactory(Engine& engine)
{
    using namespace luabind;
    module(engine.State())
    [
        class_<ObjectFactory>("object_factory")
            .def("register", (void (ObjectFactory::*)(const char*, const char*, const char*, const char*))(&ObjectFactory::RegisterScriptClass))
            .def("register", (void (ObjectFactory::*)(const char*, const char*, const char*))(&ObjectFactory::RegisterScriptClass))
    ];
}
} // namespace noolith::script
