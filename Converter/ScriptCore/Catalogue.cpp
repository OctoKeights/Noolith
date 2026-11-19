// The engine's script API as the game itself lists it (gamedata\scripts\lua_help.script, written
// by the original engine: every class, constant and function it exports to Lua). Whatever isn't
// ported yet becomes a placeholder: classes the scripts can derive from and create, their
// constants with the game's values, and functions that report themselves by name when called
// (Engine::MissingApi) and return nil. As the port grows, real exports replace them.

#include "Compiler.h"

#include "LuaInclude.h"
#include "ScriptCore.h"

#include <cctype>
#include <map>
#include <sstream>

namespace noolith::script
{
namespace
{
struct CatalogueClass
{
    std::string name;
    std::vector<std::string> bases;
    std::vector<std::pair<std::string, std::string>> constants;
    std::vector<std::string> methods;
};

struct Catalogue
{
    std::vector<CatalogueClass> classes;
    std::map<std::string, std::vector<std::string>> namespaces; // "" = global functions
};

std::string TrimText(const std::string& s)
{
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a])))
        ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1])))
        --b;
    return s.substr(a, b - a);
}

bool IsIdentifier(const std::string& s)
{
    if (s.empty() || !(std::isalpha(static_cast<unsigned char>(s[0])) || s[0] == '_'))
        return false;
    for (char c : s)
        if (!(std::isalnum(static_cast<unsigned char>(c)) || c == '_'))
            return false;
    return true;
}

Catalogue Parse(const std::string& text)
{
    Catalogue out;
    std::istringstream in(text);
    std::string line;
    CatalogueClass* current = nullptr;
    std::vector<std::string> nsStack;
    bool inNamespaces = false;
    while (std::getline(in, line))
    {
        const std::string t = TrimText(line);
        // The original games write "C++ class x : y {" ... "};"; Anomaly's file "class x : y {" ... "}".
        const bool cppClass = t.rfind("C++ class ", 0) == 0;
        if (cppClass || (!current && t.rfind("class ", 0) == 0 && t.find('{') != std::string::npos))
        {
            std::string head = t.substr(cppClass ? 10 : 6);
            const size_t brace = head.find('{');
            if (brace != std::string::npos)
                head = head.substr(0, brace);
            CatalogueClass c;
            const size_t colon = head.find(':');
            c.name = TrimText(head.substr(0, colon));
            if (colon != std::string::npos)
            {
                std::stringstream bases(head.substr(colon + 1));
                std::string base;
                while (std::getline(bases, base, ','))
                    if (IsIdentifier(TrimText(base)))
                        c.bases.push_back(TrimText(base));
            }
            if (IsIdentifier(c.name))
            {
                out.classes.push_back(c);
                current = &out.classes.back();
            }
            continue;
        }
        // The original games: the global functions in "namespace  {" with the others nested in it.
        // Anomaly's file: "global {" and each namespace on its own.
        if (t.rfind("namespace", 0) == 0 || (!current && t.rfind("global", 0) == 0 && TrimText(t.substr(6)) == "{"))
        {
            inNamespaces = true;
            std::string name = t.rfind("global", 0) == 0 ? std::string() : TrimText(t.substr(9));
            if (!name.empty() && name.back() == '{')
                name.pop_back();
            nsStack.push_back(TrimText(name));
            continue;
        }
        if (t == "};" || t == "}")
        {
            if (current)
                current = nullptr;
            else if (!nsStack.empty())
                nsStack.pop_back();
            continue;
        }
        if (current)
        {
            if (t.rfind("const ", 0) == 0)
            {
                const size_t eq = t.find('=');
                if (eq != std::string::npos)
                {
                    const std::string name = TrimText(t.substr(6, eq - 6));
                    std::string value = TrimText(t.substr(eq + 1));
                    if (!value.empty() && value.back() == ';')
                        value.pop_back();
                    if (IsIdentifier(name))
                        current->constants.emplace_back(name, TrimText(value));
                }
            }
            else if (t.rfind("function ", 0) == 0)
            {
                const std::string name = TrimText(t.substr(9, t.find('(') - 9));
                if (IsIdentifier(name))
                    current->methods.push_back(name);
            }
            continue;
        }
        if (inNamespaces && t.rfind("function ", 0) == 0 && !nsStack.empty())
        {
            const std::string name = TrimText(t.substr(9, t.find('(') - 9));
            std::string ns;
            for (const std::string& part : nsStack)
                if (!part.empty())
                    ns += (ns.empty() ? "" : ".") + part;
            if (IsIdentifier(name))
                out.namespaces[ns].push_back(name);
        }
    }
    return out;
}

bool GlobalDefined(lua_State* L, const std::string& name)
{
    lua_pushstring(L, name.c_str());
    lua_rawget(L, LUA_GLOBALSINDEX);
    const bool defined = !lua_isnil(L, -1);
    lua_pop(L, 1);
    return defined;
}

std::string Quote(const std::string& s) { return "\"" + s + "\""; }

// Classes the engine exports that Call of Pripyat's lua_help.script (made before them) leaves out,
// with their bases as OpenXRay exports them.
const char* const Supplement[][2] = {
    {"CGameObject", ""},
    {"CPhysicObject", "CGameObject"}, // Shadow of Chernobyl's lua_help.script leaves it out, its class registrator names it
    {"CHelmet", "CGameObject"},
    {"CSimpleDetector", "CGameObject"},
    {"CAdvancedDetector", "CGameObject"},
    {"CEliteDetector", "CGameObject"},
    {"CScientificDetector", "CGameObject"},
    {"CWeaponMagazined", "CGameObject"},
    {"CWeaponStatMgun", "CGameObject"},
    {"attachable_item", "CGameObject"},
    {"cse_alife_item_helmet", "cse_alife_item"},
    {"CUIListItemEx", "CUIListBoxItem"},
    {"game_sv_Deathmatch", ""},
};
} // namespace

namespace
{
// __noolith_has_member(class, name): a luabind class has the member (C++ method or script one).
int HasMember(lua_State* L)
{
    bool has = false;
    if (luabind::detail::is_class_rep(L, 1) && lua_isstring(L, 2))
    {
        auto* crep = static_cast<luabind::detail::class_rep*>(lua_touserdata(L, 1));
        crep->get_table(L);
        lua_pushvalue(L, 2);
        lua_rawget(L, -2);
        has = !lua_isnil(L, -1);
        lua_pop(L, 2);
    }
    lua_pushboolean(L, has);
    return 1;
}

// __noolith_add_constant(class, name, value): a ported C++ class gets one of the game's constants
// (game_object.enemy) it doesn't have yet, where luabind finds a class's statics.
int AddConstant(lua_State* L)
{
    if (luabind::detail::is_class_rep(L, 1) && lua_isstring(L, 2))
    {
        auto* crep = static_cast<luabind::detail::class_rep*>(lua_touserdata(L, 1));
        if (crep->static_constants().find(lua_tostring(L, 2)) == crep->static_constants().end())
        {
            crep->get_default_table(L);
            lua_pushvalue(L, 2);
            lua_rawget(L, -2);
            const bool known = !lua_isnil(L, -1);
            lua_pop(L, 1);
            if (!known)
            {
                lua_pushvalue(L, 2);
                lua_pushvalue(L, 3);
                lua_rawset(L, -3);
            }
            lua_pop(L, 1);
        }
    }
    return 0;
}
} // namespace

void Engine::RegisterCatalogue()
{
    lua_pushcfunction(L, &HasMember);
    lua_setfield(L, LUA_GLOBALSINDEX, "__noolith_has_member");
    lua_pushcfunction(L, &AddConstant);
    lua_setfield(L, LUA_GLOBALSINDEX, "__noolith_add_constant");
    std::string text;
    if (!host.ReadFile(scriptsDir + "/lua_help.script", text))
    {
        host.Log(LogLevel::Warning, "No lua_help.script in the game's scripts: the engine functions not ported yet are missing.");
        return;
    }
    Catalogue catalogue = Parse(text);
    for (const auto& extra : Supplement)
    {
        bool known = false;
        for (const CatalogueClass& c : catalogue.classes)
            known = known || c.name == extra[0];
        if (!known)
        {
            CatalogueClass c;
            c.name = extra[0];
            if (*extra[1])
                c.bases.push_back(extra[1]);
            catalogue.classes.push_back(c);
        }
    }
    std::map<std::string, const CatalogueClass*> byName;
    for (const CatalogueClass& c : catalogue.classes)
        byName[c.name] = &c;

    std::ostringstream lua;
    lua << "local missing = __noolith_missing\n";
    std::set<std::string> done;
    // Classes, bases first (a script class derives from one base: the first that exists).
    std::function<void(const CatalogueClass&)> define = [&](const CatalogueClass& c) {
        if (!done.insert(c.name).second)
            return;
        if (c.name == "clsid" || ScriptExists(c.name))
            return;
        if (GlobalDefined(L, c.name))
        {
            // A ported class: the methods it doesn't have yet become placeholders, and it gets the
            // game's constants it doesn't have.
            lua << "do local c = " << c.name << "\n";
            for (const auto& [name, value] : c.constants)
                lua << "  __noolith_add_constant(c, " << Quote(name) << ", " << value << ")\n";
            std::set<std::string> methods(c.methods.begin(), c.methods.end());
            for (const std::string& m : methods)
                lua << "  if not __noolith_has_member(c, " << Quote(m) << ") then c[" << Quote(m) << "] = function(self, ...) missing("
                    << Quote(c.name + ":" + m) << ") end end\n";
            lua << "end\n";
            return;
        }
        std::string base;
        for (const std::string& b : c.bases)
        {
            if (auto it = byName.find(b); it != byName.end())
                define(*it->second);
            if (base.empty() && (GlobalDefined(L, b) || done.count(b)))
                base = b;
        }
        lua << "class " << Quote(c.name);
        if (!base.empty())
            lua << " (" << base << ")";
        lua << "\ndo local c = " << c.name << "\n";
        // The constructor isn't ported; the base's runs (so a C++ base, such as the server
        // objects' cse_alife_dynamic_object, is made with the arguments).
        lua << "  function c:__init(...) missing(" << Quote(c.name + "()") << ")";
        if (!base.empty())
            lua << " " << base << ".__init(self, ...)";
        lua << " end\n";
        for (const auto& [name, value] : c.constants)
            lua << "  c[" << Quote(name) << "] = " << value << "\n";
        std::set<std::string> methods(c.methods.begin(), c.methods.end());
        for (const std::string& m : methods)
            if (m != "__init") // members the base has already (copied into the class) stay
                lua << "  if not __noolith_has_member(c, " << Quote(m) << ") then c[" << Quote(m) << "] = function(self, ...) missing("
                    << Quote(c.name + ":" + m) << ") end end\n";
        lua << "end\n";
    };
    for (const CatalogueClass& c : catalogue.classes)
        define(c);

    // Functions: global ones, and namespaces (level, game, relation_registry, ...).
    for (const auto& [ns, functions] : catalogue.namespaces)
    {
        std::string table = "_G";
        if (!ns.empty())
        {
            const std::string root = ns.substr(0, ns.find('.'));
            if (ScriptExists(root))
                continue;
            lua << "rawset(_G, " << Quote(ns) << ", rawget(_G, " << Quote(ns) << ") or {})\n";
            table = "rawget(_G, " + Quote(ns) + ")";
        }
        lua << "do local t = " << table << "\n";
        for (const std::string& f : functions)
        {
            const std::string full = ns.empty() ? f : ns + "." + f;
            if (ns.empty() && (GlobalDefined(L, f) || ScriptExists(f)))
                continue;
            lua << "  if rawget(t, " << Quote(f) << ") == nil then rawset(t, " << Quote(f) << ", function(...) missing(" << Quote(full)
                << ") end) end\n";
        }
        lua << "end\n";
    }

    const std::string chunk = lua.str();
    std::string error;
    const int top = lua_gettop(L);
    if (!LoadBuffer(chunk, "=lua_help", "", error) || !Call(0, 0, error))
        host.Log(LogLevel::Error, "Engine function placeholders: " + error);
    lua_settop(L, top);
}
} // namespace noolith::script
