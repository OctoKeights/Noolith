// The engine's functions for the game's scripts that are ported so far, as OpenXRay exports them:
// xrScriptEngine/ScriptEngineScript.cpp (log, flush, prefetch, bit_*, editor, user_name),
// xrServerEntities/script_ini_file_script.cpp (ini_file), script_fvector_script.cpp (vector,
// vector2, Fbox, Frect), script_fcolor_script.cpp, script_flags_script.cpp. Everything else the
// scripts can call comes from the game's own lua_help.script as placeholders (Catalogue.cpp).

#include "Compiler.h"

#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <random>
#include <stdexcept>

namespace noolith::script
{
namespace
{
// ---------------------------------------------------------------------------------------------
// Core (ScriptEngineScript.cpp)

void LuaLog(lua_State* L, const char* message)
{
    if (Engine* engine = Engine::Get(L))
        engine->Print(message ? message : "");
}

// ---------------------------------------------------------------------------------------------
// ini_file (CScriptIniFile)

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

bool IniRLine(const ScriptIni* self, const char* s, int line, luabind::string& name, luabind::string& value)
{
    if (!s || !self->Get().SectionExist(s))
        throw std::runtime_error(std::string("Cannot find section ") + (s ? s : "(nil)"));
    name.clear();
    value.clear();
    const Ini::Item* item = nullptr;
    if (!self->Get().ReadLine(s, line, item))
        return false;
    name = item->name.c_str();
    if (item->hasValue)
        value = item->value.c_str();
    return true;
}

// ---------------------------------------------------------------------------------------------
// Math (Fvector and friends, xrCore/_vector3d.h)

struct Fvector2
{
    float x = 0, y = 0;
    Fvector2& set(float a, float b) { x = a; y = b; return *this; }
    Fvector2& set(const Fvector2& v) { return set(v.x, v.y); }
};

struct Fbox
{
    Fvector min, max;
};

struct Frect
{
    float x1 = 0, y1 = 0, x2 = 0, y2 = 0;
    Frect& set(float a, float b, float c, float d) { x1 = a; y1 = b; x2 = c; y2 = d; return *this; }
};

struct Fcolor
{
    float r = 0, g = 0, b = 0, a = 0;
    Fcolor& set(float R, float G, float B, float A) { r = R; g = G; b = B; a = A; return *this; }
    Fcolor& set(const Fcolor& c) { return set(c.r, c.g, c.b, c.a); }
    Fcolor& set(uint32_t argb)
    {
        return set(((argb >> 16) & 0xFF) / 255.0f, ((argb >> 8) & 0xFF) / 255.0f, (argb & 0xFF) / 255.0f, ((argb >> 24) & 0xFF) / 255.0f);
    }
};

template <typename T>
struct Flags
{
    T flags = 0;
    T get() const { return flags; }
    Flags& zero() { flags = 0; return *this; }
    Flags& one() { flags = static_cast<T>(~T(0)); return *this; }
    Flags& invert() { flags = static_cast<T>(~flags); return *this; }
    Flags& invert(const Flags& f) { flags = static_cast<T>(~f.flags); return *this; }
    Flags& invert(T mask) { flags ^= mask; return *this; }
    Flags& assign(const Flags& f) { flags = f.flags; return *this; }
    Flags& assign(T mask) { flags = mask; return *this; }
    Flags& or_(T mask) { flags |= mask; return *this; }
    Flags& or_(const Flags& f, T mask) { flags = static_cast<T>(f.flags | mask); return *this; }
    Flags& and_(T mask) { flags &= mask; return *this; }
    Flags& and_(const Flags& f, T mask) { flags = static_cast<T>(f.flags & mask); return *this; }
    Flags& set(T mask, bool value) { if (value) flags |= mask; else flags &= static_cast<T>(~mask); return *this; }
    bool is(T mask) const { return mask == (flags & mask); }
    bool is_any(T mask) const { return (flags & mask) != 0; }
    bool test(T mask) const { return (flags & mask) != 0; }
    bool equal(const Flags& f) const { return flags == f.flags; }
    bool equal(const Flags& f, T mask) const { return (flags & mask) == (f.flags & mask); }
};

template <typename T>
luabind::scope ExportFlags(const char* name)
{
    using namespace luabind;
    using F = Flags<T>;
    return class_<F>(name)
        .def(constructor<>())
        .def("get", &F::get)
        .def("zero", &F::zero, policy::return_reference_to<1>())
        .def("one", &F::one, policy::return_reference_to<1>())
        .def("invert", (F & (F::*)())(&F::invert), policy::return_reference_to<1>())
        .def("invert", (F & (F::*)(const F&))(&F::invert), policy::return_reference_to<1>())
        .def("invert", (F & (F::*)(T))(&F::invert), policy::return_reference_to<1>())
        .def("assign", (F & (F::*)(const F&))(&F::assign), policy::return_reference_to<1>())
        .def("assign", (F & (F::*)(T))(&F::assign), policy::return_reference_to<1>())
        .def("or", (F & (F::*)(T))(&F::or_), policy::return_reference_to<1>())
        .def("or", (F & (F::*)(const F&, T))(&F::or_), policy::return_reference_to<1>())
        .def("and", (F & (F::*)(T))(&F::and_), policy::return_reference_to<1>())
        .def("and", (F & (F::*)(const F&, T))(&F::and_), policy::return_reference_to<1>())
        .def("set", &F::set, policy::return_reference_to<1>())
        .def("is", &F::is)
        .def("is_any", &F::is_any)
        .def("test", &F::test)
        .def("equal", (bool (F::*)(const F&) const)(&F::equal))
        .def("equal", (bool (F::*)(const F&, T) const)(&F::equal));
}
} // namespace

void ExportCore(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();
    module(L)
    [
        def("log", &LuaLog),
        def("log1", &LuaLog),
        def("error_log", +[](lua_State* state, const char*) { ::lua_error(state); }),
        def("flush", +[]() {}),
        def("flush1", +[]() {}),
        def("prefetch", +[](lua_State* state, const char* file) {
            if (Engine* e = Engine::Get(state))
                e->ProcessFile(file ? file : "", true);
        }),
        def("bit_and", +[](int i, int j) { return i & j; }),
        def("bit_or", +[](int i, int j) { return i | j; }),
        def("bit_xor", +[](int i, int j) { return i ^ j; }),
        def("bit_not", +[](int i) { return ~i; }),
        def("editor", +[]() { return false; }),
        def("user_name", +[]() { return "player"; }),
        def("command_line", +[]() { return ""; }),
        def("app_ready", +[]() { return true; }),
        def("IsGameTypeSingle", +[]() { return true; }),
        def("time_global", +[](lua_State* state) -> uint32_t {
            Engine* e = Engine::Get(state);
            return e ? e->GetHost().TimeGlobal() : 0u;
        })
    ];
}

void ExportMath(Engine& engine)
{
    using namespace luabind;
    using policy::return_reference_to;
    module(engine.State())
    [
        class_<Fvector>("vector")
            .def_readwrite("x", &Fvector::x)
            .def_readwrite("y", &Fvector::y)
            .def_readwrite("z", &Fvector::z)
            .def(constructor<>())
            .def("set", (Fvector & (Fvector::*)(float, float, float))(&Fvector::set), return_reference_to<1>())
            .def("set", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::set), return_reference_to<1>())
            .def("add", (Fvector & (Fvector::*)(float))(&Fvector::add), return_reference_to<1>())
            .def("add", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::add), return_reference_to<1>())
            .def("add", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::add), return_reference_to<1>())
            .def("add", (Fvector & (Fvector::*)(const Fvector&, float))(&Fvector::add), return_reference_to<1>())
            .def("sub", (Fvector & (Fvector::*)(float))(&Fvector::sub), return_reference_to<1>())
            .def("sub", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::sub), return_reference_to<1>())
            .def("sub", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::sub), return_reference_to<1>())
            .def("sub", (Fvector & (Fvector::*)(const Fvector&, float))(&Fvector::sub), return_reference_to<1>())
            .def("mul", (Fvector & (Fvector::*)(float))(&Fvector::mul), return_reference_to<1>())
            .def("mul", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::mul), return_reference_to<1>())
            .def("mul", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::mul), return_reference_to<1>())
            .def("mul", (Fvector & (Fvector::*)(const Fvector&, float))(&Fvector::mul), return_reference_to<1>())
            .def("div", (Fvector & (Fvector::*)(float))(&Fvector::div), return_reference_to<1>())
            .def("div", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::div), return_reference_to<1>())
            .def("div", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::div), return_reference_to<1>())
            .def("div", (Fvector & (Fvector::*)(const Fvector&, float))(&Fvector::div), return_reference_to<1>())
            .def("invert", (Fvector & (Fvector::*)())(&Fvector::invert), return_reference_to<1>())
            .def("invert", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::invert), return_reference_to<1>())
            .def("min", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::min), return_reference_to<1>())
            .def("min", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::min), return_reference_to<1>())
            .def("max", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::max), return_reference_to<1>())
            .def("max", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::max), return_reference_to<1>())
            .def("abs", &Fvector::abs, return_reference_to<1>())
            .def("similar", &Fvector::similar)
            .def("set_length", &Fvector::set_length, return_reference_to<1>())
            .def("align", &Fvector::align, return_reference_to<1>())
            .def("clamp", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::clamp), return_reference_to<1>())
            .def("clamp", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::clamp), return_reference_to<1>())
            .def("inertion", &Fvector::inertion, return_reference_to<1>())
            .def("average", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::average), return_reference_to<1>())
            .def("average", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::average), return_reference_to<1>())
            .def("lerp", &Fvector::lerp, return_reference_to<1>())
            .def("mad", (Fvector & (Fvector::*)(const Fvector&, float))(&Fvector::mad), return_reference_to<1>())
            .def("mad", (Fvector & (Fvector::*)(const Fvector&, const Fvector&, float))(&Fvector::mad), return_reference_to<1>())
            .def("mad", (Fvector & (Fvector::*)(const Fvector&, const Fvector&))(&Fvector::mad), return_reference_to<1>())
            .def("mad", (Fvector & (Fvector::*)(const Fvector&, const Fvector&, const Fvector&))(&Fvector::mad), return_reference_to<1>())
            .def("square_magnitude", &Fvector::square_magnitude)
            .def("magnitude", &Fvector::magnitude)
            .def("normalize_magnitude", &Fvector::normalize_magnitude)
            .def("normalize", (Fvector & (Fvector::*)())(&Fvector::normalize), return_reference_to<1>())
            .def("normalize", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::normalize), return_reference_to<1>())
            .def("normalize_safe", (Fvector & (Fvector::*)())(&Fvector::normalize_safe), return_reference_to<1>())
            .def("normalize_safe", (Fvector & (Fvector::*)(const Fvector&))(&Fvector::normalize_safe), return_reference_to<1>())
            .def("random_dir", &Fvector::random_dir, return_reference_to<1>())
            .def("dotproduct", &Fvector::dotproduct)
            .def("crossproduct", &Fvector::crossproduct, return_reference_to<1>())
            .def("distance_to_xz", &Fvector::distance_to_xz)
            .def("distance_to_sqr", &Fvector::distance_to_sqr)
            .def("distance_to", &Fvector::distance_to)
            .def("getH", &Fvector::getH)
            .def("getP", &Fvector::getP)
            .def("setHP", &Fvector::setHP, return_reference_to<1>())
            .def("reflect", &Fvector::reflect, return_reference_to<1>())
            .def("slide", &Fvector::slide, return_reference_to<1>()),

        class_<Fvector2>("vector2")
            .def_readwrite("x", &Fvector2::x)
            .def_readwrite("y", &Fvector2::y)
            .def(constructor<>())
            .def("set", (Fvector2 & (Fvector2::*)(float, float))(&Fvector2::set), return_reference_to<1>())
            .def("set", (Fvector2 & (Fvector2::*)(const Fvector2&))(&Fvector2::set), return_reference_to<1>()),

        class_<Fbox>("Fbox")
            .def_readwrite("min", &Fbox::min)
            .def_readwrite("max", &Fbox::max)
            .def(constructor<>()),

        class_<Frect>("Frect")
            .def(constructor<>())
            .def("set", &Frect::set, return_reference_to<1>())
            .def_readwrite("x1", &Frect::x1)
            .def_readwrite("x2", &Frect::x2)
            .def_readwrite("y1", &Frect::y1)
            .def_readwrite("y2", &Frect::y2),

        class_<Fcolor>("fcolor")
            .def_readwrite("r", &Fcolor::r)
            .def_readwrite("g", &Fcolor::g)
            .def_readwrite("b", &Fcolor::b)
            .def_readwrite("a", &Fcolor::a)
            .def(constructor<>())
            .def("set", (Fcolor & (Fcolor::*)(float, float, float, float))(&Fcolor::set), return_reference_to<1>())
            .def("set", (Fcolor & (Fcolor::*)(const Fcolor&))(&Fcolor::set), return_reference_to<1>())
            .def("set", (Fcolor & (Fcolor::*)(uint32_t))(&Fcolor::set), return_reference_to<1>()),

        ExportFlags<uint8_t>("flags8"),
        ExportFlags<uint16_t>("flags16"),
        ExportFlags<uint32_t>("flags32")
    ];
}

void ExportIni(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    module(engine.State())
    [
        class_<ScriptIni>("ini_file")
            .def(constructor<const char*>())
            .def(constructor<const char*, const char*>())
            .def("fname", &ScriptIni::Fname)
            .def("section_exist", &ScriptIni::SectionExist)
            .def("line_exist", &ScriptIni::LineExist)
            .def("line_count", &ScriptIni::LineCount)
            .def("section_count", &ScriptIni::SectionCount)
            .def("r_string", &ScriptIni::RString)
            .def("r_string_wq", &ScriptIni::RStringWq)
            .def("r_string_wb", &ScriptIni::RStringWq)
            .def("r_bool", &ScriptIni::RBool)
            .def("r_u32", &ScriptIni::RU32)
            .def("r_s32", &ScriptIni::RS32)
            .def("r_float", &ScriptIni::RFloat)
            .def("r_clsid", &ScriptIni::RClsid)
            .def("r_line", &IniRLine, policy_list<out_value<4>, out_value<5>>())
            .def("w_string", &ScriptIni::WString)
            .def("remove_line", &ScriptIni::RemoveLine),
        def("system_ini", +[](lua_State* state) -> ScriptIni* {
            Engine* e = Engine::Get(state);
            std::shared_ptr<void>& kept = e->Singleton("system_ini");
            if (!kept)
                kept = std::make_shared<ScriptIni>(e->SystemIni());
            return static_cast<ScriptIni*>(kept.get());
        }),
        def("game_ini", +[](lua_State* state) -> ScriptIni* {
            Engine* e = Engine::Get(state);
            std::shared_ptr<void>& kept = e->Singleton("game_ini");
            if (!kept)
                kept = std::make_shared<ScriptIni>(e->GameIni());
            return static_cast<ScriptIni*>(kept.get());
        }),
        def("create_ini_file", +[](lua_State* state, const char* text) -> ScriptIni* {
            return new ScriptIni(Engine::Get(state)->ParseConfig(text ? text : ""));
        }, adopt<0>())
    ];
}
} // namespace noolith::script
