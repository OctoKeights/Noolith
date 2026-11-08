#pragma once

// The console's variables as the games' scripts and option dialogs see them (OpenXRay
// xrEngine/XR_IOConsole: get_float, get_bool, the token lists, "name value" commands): typed
// values with their ranges and token tables, the game's defaults for the ones the menus edit, and
// a user.ltx-like file to keep the player's choices. The host (Noolith) applies the ones it
// honours through the change callback. Plain C++, no Unreal.

#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
/** One entry of a token variable's table (xr_token): a name the string table may translate, and its id. */
struct ConsoleToken
{
    std::string name;
    int id = 0;
};

class Console
{
public:
    enum class Type
    {
        Bool,
        Int,
        Float,
        String,
        Token
    };

    struct Variable
    {
        Type type = Type::String;
        std::string value; // bools "0"/"1", ints and floats as text, tokens by name
        float min = 0.0f, max = 1.0f; // ints and floats
        std::vector<ConsoleToken> tokens;
    };

    /** Registers the variables the games' option dialogs edit, with X-Ray's defaults. */
    NOOLITH_DATA_API Console();

    NOOLITH_DATA_API void RegisterBool(const std::string& name, bool value);
    NOOLITH_DATA_API void RegisterInt(const std::string& name, int value, int min, int max);
    NOOLITH_DATA_API void RegisterFloat(const std::string& name, float value, float min, float max);
    NOOLITH_DATA_API void RegisterString(const std::string& name, const std::string& value);
    NOOLITH_DATA_API void RegisterToken(const std::string& name, const std::vector<ConsoleToken>& tokens, int value);
    /** Replaces a token variable's table (the host's display modes, sound devices), keeping the value if it's still there. */
    NOOLITH_DATA_API void SetTokens(const std::string& name, const std::vector<ConsoleToken>& tokens);

    NOOLITH_DATA_API bool Has(const std::string& name) const;
    NOOLITH_DATA_API const Variable* Find(const std::string& name) const;
    NOOLITH_DATA_API float GetFloat(const std::string& name, float* min = nullptr, float* max = nullptr) const;
    NOOLITH_DATA_API int GetInt(const std::string& name, int* min = nullptr, int* max = nullptr) const;
    NOOLITH_DATA_API bool GetBool(const std::string& name) const;
    NOOLITH_DATA_API std::string GetString(const std::string& name) const;
    /** A token variable's current token name ("gd_stalker"), or the string value. */
    NOOLITH_DATA_API std::string GetToken(const std::string& name) const;
    NOOLITH_DATA_API int GetTokenId(const std::string& name) const;
    NOOLITH_DATA_API const std::vector<ConsoleToken>* GetTokens(const std::string& name) const;

    /**
     * Sets a variable from "name value" (a bool from 1/0/on/off/true/false, a token by name or id,
     * numbers clamped to their range). True if the command named a variable, whether or not the
     * value was accepted; false for anything else (a command the engine or the host answers).
     */
    NOOLITH_DATA_API bool Execute(const std::string& command);
    /** Sets a variable by name and text; false if there's no such variable. */
    NOOLITH_DATA_API bool Set(const std::string& name, const std::string& value);

    /** Called after a variable changes (name), for the host to apply it. */
    std::function<void(const std::string& name)> onChanged;

    /** user.ltx: one "name value" per line, the variables that aren't at their defaults too. */
    NOOLITH_DATA_API std::string SaveText() const;
    NOOLITH_DATA_API void LoadText(const std::string& text);

    NOOLITH_DATA_API const std::map<std::string, Variable>& Variables() const { return variables; }

private:
    std::map<std::string, Variable> variables;
};
} // namespace noolith
