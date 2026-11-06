#pragma once

// First include of every file of the script engine core (and of luabind, Private/Luabind): the core
// is plain C++ built here and in a test harness outside Unreal, in Unreal with its own files only
// (no unity build), so Unreal's warnings-as-errors for its own style (shadowed names, #if on
// undefined macros) and the conversion warnings luabind's templates set off are turned off for the
// whole file - template warnings are reported where the template is used, not in its header.
#if defined(_MSC_VER)
#pragma warning(disable : 4018 4100 4127 4146 4189 4244 4245 4250 4251 4267 4275 4305 4310 4324 4389 4456 4457 4458 4459 4505 4611 4646 4668 4701 4702 4703 4706 4800 4834 4996 5038 5054)
#endif
