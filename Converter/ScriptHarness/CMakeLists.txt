# NoolithScriptHarness: the script engine (Source/NoolithScript/Private/Core) with luabind and
# LuaJIT, run on a converted game outside Unreal. Built when NOOLITH_BUILD_SCRIPT_HARNESS is on.
#
# LuaJIT: on Windows x64 it's built here from Source/ThirdParty/LuaJIT (the amalgamated sources
# with the interpreter in lib/Win64/lj_vm.lib, as the NoolithScript module does). Elsewhere give
# NOOLITH_LUAJIT_LIBRARY: a static libluajit.a of OpenXRay's LuaJIT at the commit in
# Source/ThirdParty/LuaJIT/README.md (see README.md here).

set(NOOLITH_SOURCE "${CMAKE_CURRENT_SOURCE_DIR}/../../Source")
set(NOOLITH_LUAJIT_LIBRARY "" CACHE FILEPATH "A static LuaJIT library (OpenXRay's fork) for platforms other than Windows x64")

file(GLOB HARNESS_CORE "${NOOLITH_SOURCE}/NoolithScript/Private/Core/*.cpp")
file(GLOB HARNESS_LUABIND "${NOOLITH_SOURCE}/ThirdParty/luabind/src/*.cpp")

add_executable(NoolithScriptHarness main.cpp ${HARNESS_CORE} ${HARNESS_LUABIND})
target_compile_features(NoolithScriptHarness PRIVATE cxx_std_20)
target_include_directories(NoolithScriptHarness PRIVATE "${NOOLITH_SOURCE}/NoolithScript/Private/Core")
# Third-party headers: their warnings aren't ours.
target_include_directories(NoolithScriptHarness SYSTEM PRIVATE
    "${NOOLITH_SOURCE}/ThirdParty/LuaJIT/src"
    "${NOOLITH_SOURCE}/ThirdParty/luabind")
target_link_libraries(NoolithScriptHarness PRIVATE NoolithData)

# Third-party sources likewise.
if(MSVC)
    set_source_files_properties(${HARNESS_LUABIND} PROPERTIES COMPILE_OPTIONS "/W0")
    # luabind reports errors with C++ exceptions; the core's files are large.
    target_compile_options(NoolithScriptHarness PRIVATE /EHsc /bigobj)
else()
    set_source_files_properties(${HARNESS_LUABIND} PROPERTIES COMPILE_OPTIONS "-w")
    # luabind's module(L)[a, b, ...] is a comma in a subscript, which C++20 deprecates.
    target_compile_options(NoolithScriptHarness PRIVATE -Wno-comma-subscript)
endif()

if(WIN32 AND CMAKE_SIZEOF_VOID_P EQUAL 8)
    enable_language(C)
    add_library(NoolithHarnessLuaJIT STATIC "${NOOLITH_SOURCE}/ThirdParty/LuaJIT/src/ljamalg.c")
    target_include_directories(NoolithHarnessLuaJIT PUBLIC "${NOOLITH_SOURCE}/ThirdParty/LuaJIT/src")
    if(MSVC)
        target_compile_options(NoolithHarnessLuaJIT PRIVATE /W0 /fp:precise)
    endif()
    target_link_libraries(NoolithHarnessLuaJIT PUBLIC "${NOOLITH_SOURCE}/ThirdParty/LuaJIT/lib/Win64/lj_vm.lib")
    target_link_libraries(NoolithScriptHarness PRIVATE NoolithHarnessLuaJIT)
elseif(NOOLITH_LUAJIT_LIBRARY)
    target_link_libraries(NoolithScriptHarness PRIVATE "${NOOLITH_LUAJIT_LIBRARY}" ${CMAKE_DL_LIBS})
    if(UNIX)
        target_link_libraries(NoolithScriptHarness PRIVATE m pthread)
    endif()
else()
    message(FATAL_ERROR "NoolithScriptHarness: set NOOLITH_LUAJIT_LIBRARY to a static LuaJIT library (see Converter/ScriptHarness/README.md)")
endif()
