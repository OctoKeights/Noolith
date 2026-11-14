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
#include "ScriptIni.h"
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
        // ErrorLog: X-Ray logs the message and stops on R_ASSERT2. Here the script stops with a Lua
        // error that keeps the message (luabind turns a std::exception into one; a bare lua_error
        // from inside the binding came out as "Unknown C++ exception").
        def("error_log", +[](const char* message) { throw std::runtime_error(message ? message : "error_log"); }),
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
        // The option to save at important moments (psActorFlags' AF_IMPORTANT_SAVE, g_important_save).
        def("IsImportantSave", +[](lua_State* state) {
            Engine* e = Engine::Get(state);
            return e && e->GetConsole().GetBool("g_important_save");
        }),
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
            // Lua owns it (adopt) and frees it as luabind frees, so it is made as luabind makes it, not with new.
            return luabind::luabind_new<ScriptIni>(Engine::Get(state)->ParseConfig(text ? text : ""));
        }, adopt<0>())
    ];
}
} // namespace noolith::script
