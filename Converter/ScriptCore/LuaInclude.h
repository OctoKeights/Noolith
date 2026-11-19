#pragma once

// LuaJIT and luabind for the script engine core, with the third-party headers' warnings off.

#if defined(_MSC_VER)
#pragma warning(push, 0)
#pragma warning(disable : 4100 4127 4189 4244 4245 4267 4389 4456 4457 4458 4459 4668 4702 4996 5038)
#endif

#include "lua.hpp"

#include <luabind/luabind.hpp>
#include <luabind/class_info.hpp>
#include <luabind/operator.hpp>
#include <luabind/out_value_policy.hpp>
#include <luabind/adopt_policy.hpp>
#include <luabind/return_reference_to_policy.hpp>
#include <luabind/detail/class_rep.hpp>

#if defined(_MSC_VER)
#pragma warning(pop)
#endif
