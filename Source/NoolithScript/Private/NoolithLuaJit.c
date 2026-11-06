/*
 * Compiles LuaJIT (Source/ThirdParty/LuaJIT, OpenXRay's fork at the commit xray-16 uses) as part of
 * the NoolithScript module: its amalgamated build, the same as LuaJIT's msvcbuild.bat "amalg", with
 * the interpreter (lj_vm.lib) linked in by NoolithScript.Build.cs. Edit nothing here; see
 * Source/ThirdParty/LuaJIT/README.md for how the generated files were made.
 */

/* Third-party C: Unreal's warning levels don't apply to it. */
#if defined(_MSC_VER)
#pragma warning(push, 0)
#pragma warning(disable : 4005 4127 4130 4131 4146 4189 4200 4201 4204 4210 4214 4232 4244 4245 4267 4295 4310 4324 4334 4389 4456 4457 4459 4668 4701 4702 4703 4706 4710 4711 4820 4996 5045 5105)
/* LuaJIT's number handling expects strict IEEE arithmetic. */
#pragma float_control(precise, on, push)
#endif

/* Modular (editor) builds: the Lua API is exported from this module's DLL for the modules using it. */
#if defined(IS_MONOLITHIC) && !IS_MONOLITHIC
#define LUA_BUILD_AS_DLL
#endif

#include "../../ThirdParty/LuaJIT/src/ljamalg.c"

#if defined(_MSC_VER)
#pragma float_control(pop)
#pragma warning(pop)
#endif
