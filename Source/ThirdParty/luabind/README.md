# luabind

OpenXRay's luabind (luabind-deboostified), the C++/Lua binding X-Ray's script engine and every
script export of the engine are written with: https://github.com/OpenXRay/luabind-deboostified,
commit 8da131b830f2615115c65438d48ac52cb9b7fa00 (the one xray-16 uses), MIT licence (LICENSE).

- `luabind/` - its headers, unchanged.
- `src/` - its sources (without `headertest.cpp`); NoolithScript compiles them through
  `Source/NoolithScript/Private/Luabind/*.cpp`, one file each, with Unreal's warnings off.

One change of Noolith's, marked "Noolith:": a call of a C++ class (or of a script class built on
one) that matches none of its constructors raises an error (`class_rep::constructor_dispatcher`,
with `object_rep::has_instance`), where luabind returned an object without its C++ instance that
crashed the first time it was used (X-Ray's backward-compatible mode lets mismatched calls through
quietly).

It runs on LuaJIT (`../LuaJIT`) and needs C++ exceptions and RTTI, which NoolithScript turns on
for itself (NoolithScript.Build.cs). To update it, replace both folders with a newer commit's and
add or remove the matching files in `Private/Luabind`.
