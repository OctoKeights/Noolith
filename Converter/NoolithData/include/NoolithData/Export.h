#pragma once

// NOOLITH_DATA_API marks the library functions other modules call.
//
// Inside Unreal, NoolithData is its own module, so in editor (modular) builds it is a DLL and
// anything the Noolith module calls must be exported. Unreal Build Tool defines NOOLITHDATA_API as
// DLLEXPORT while compiling NoolithData, DLLIMPORT for modules that depend on it, and as empty in
// monolithic (packaged) builds. The library sources don't include Unreal headers, so DLLEXPORT and
// DLLIMPORT are defined here when Unreal hasn't defined them (with the same text as Unreal's).
//
// Outside Unreal (CMake: CLI and tests) the library is static and the macro is empty.
#if defined(NOOLITHDATA_API)
    #if !defined(DLLEXPORT)
        #if defined(_MSC_VER)
            #define DLLEXPORT __declspec(dllexport)
            #define DLLIMPORT __declspec(dllimport)
        #else
            #define DLLEXPORT __attribute__((visibility("default")))
            #define DLLIMPORT __attribute__((visibility("default")))
        #endif
    #endif
    #define NOOLITH_DATA_API NOOLITHDATA_API
#else
    #define NOOLITH_DATA_API
#endif
