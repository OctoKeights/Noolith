cmake_minimum_required(VERSION 3.20)

project(NoolithConverter
    VERSION 0.1.0
    DESCRIPTION "Install-time converter that turns S.T.A.L.K.E.R. game data into Noolith formats"
    LANGUAGES CXX)

if(NOT CMAKE_CXX_STANDARD)
    set(CMAKE_CXX_STANDARD 17)
endif()
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(MSVC)
    add_compile_options(/W4 /permissive- /utf-8 /MP)
    add_compile_definitions(_CRT_SECURE_NO_WARNINGS NOMINMAX WIN32_LEAN_AND_MEAN UNICODE _UNICODE)
else()
    add_compile_options(-Wall -Wextra)
endif()

option(NOOLITH_BUILD_TESTS "Build the NoolithData self-tests" ON)
option(NOOLITH_BUILD_SCRIPT_HARNESS "Build NoolithScriptHarness, the game's scripts run outside Unreal (ScriptHarness/README.md)" OFF)

add_subdirectory(NoolithData)
add_subdirectory(NoolithConverter)

if(NOOLITH_BUILD_TESTS)
    enable_testing()
    add_subdirectory(Tests)
endif()

if(NOOLITH_BUILD_SCRIPT_HARNESS)
    add_subdirectory(ScriptHarness)
endif()
