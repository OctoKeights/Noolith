#pragma once

// ini_file as the scripts see it (CScriptIniFile, OpenXRay xrServerEntities/script_ini_file.cpp): an
// ini the engine opened from the configs folder, one it was given (system_ini, a server object's
// spawn_ini) or one made from text (create_ini_file). Exported by ScriptExports.cpp.

#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "ScriptCore.h"

#include <cstdlib>
#include <memory>
#include <stdexcept>
#include <string>

namespace noolith::script
{
class ScriptIni
{
public:
    explicit ScriptIni(std::unique_ptr<Ini> inIni) : owned(std::move(inIni)), ini(owned.get()) {}
    explicit ScriptIni(Ini* shared) : ini(shared) {}
    // ini_file("misc\\file.ltx"): from the configs folder ($game_config$).
    explicit ScriptIni(const char* file) : ScriptIni(Open(file)) {}
    // ini_file("$game_config$", "misc\\file.ltx")
    ScriptIni(const char* /*initial*/, const char* file) : ScriptIni(Open(file)) {}

    const Ini& Get() const { return *ini; }
    Ini& Get() { return *ini; }

    const char* Fname() const { return ini->FileName().c_str(); }
    bool SectionExist(const char* s) const { return s && ini->SectionExist(s); }
    bool LineExist(const char* s, const char* l) const { return s && l && ini->LineExist(s, l); }
    uint32_t LineCount(const char* s) const
    {
        // R_ASSERT3_CURE: a missing section counts as empty
        return s && ini->SectionExist(s) ? ini->LineCount(s) : 0;
    }
    uint32_t SectionCount() const { return ini->SectionCount(); }

    const std::string* Value(const char* s, const char* l) const
    {
        if (!s || !ini->SectionExist(s))
            throw std::runtime_error(std::string("Cannot find section ") + (s ? s : "(nil)"));
        if (!l || !ini->LineExist(s, l))
            throw std::runtime_error(std::string("Cannot find line ") + (l ? l : "(nil)") + " in [" + s + "]");
        return ini->ReadString(s, l);
    }
    const char* RString(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        return v ? v->c_str() : nullptr;
    }
    luabind::string RStringWq(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        luabind::string out = v ? luabind::string(v->c_str()) : luabind::string();
        if (!out.empty() && out.back() == '"')
            out.pop_back();
        if (!out.empty() && out.front() == '"')
            out.erase(out.begin());
        return out;
    }
    bool RBool(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        return v && Ini::IsBool(*v);
    }
    uint32_t RU32(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        return v ? static_cast<uint32_t>(std::atoi(v->c_str())) : 0;
    }
    int RS32(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        return v ? std::atoi(v->c_str()) : 0;
    }
    float RFloat(const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        return v ? static_cast<float>(std::atof(v->c_str())) : 0.0f;
    }
    int RClsid(lua_State* L, const char* s, const char* l) const
    {
        const std::string* v = Value(s, l);
        Engine* engine = Engine::Get(L);
        return engine && v ? engine->Factory().ScriptClsid(MakeClsid(*v)) : -1;
    }

    void WString(const char* s, const char* l, const char* v) { ini->WriteString(s ? s : "", l ? l : "", v ? v : ""); }
    void RemoveLine(const char* s, const char* l) { ini->RemoveLine(s ? s : "", l ? l : ""); }

private:
    static std::unique_ptr<Ini> Open(const char* file)
    {
        Engine* engine = Engine::Current();
        return engine ? engine->OpenConfig(file ? file : "") : std::make_unique<Ini>();
    }

    std::unique_ptr<Ini> owned;
    Ini* ini = nullptr;
};
} // namespace noolith::script
