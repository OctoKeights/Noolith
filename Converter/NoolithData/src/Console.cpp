#include "NoolithData/Console.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <sstream>

namespace noolith
{
namespace
{
std::string Trim(const std::string& s)
{
    const auto a = s.find_first_not_of(" \t\r\n");
    if (a == std::string::npos)
        return {};
    const auto b = s.find_last_not_of(" \t\r\n");
    return s.substr(a, b - a + 1);
}

std::string ToLower(std::string s)
{
    for (char& c : s)
        c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
}

std::string FloatText(float v)
{
    char buf[64];
    std::snprintf(buf, sizeof(buf), "%g", static_cast<double>(v));
    return buf;
}

std::vector<ConsoleToken> Tokens(std::initializer_list<const char*> names)
{
    std::vector<ConsoleToken> t;
    int id = 0;
    for (const char* n : names)
        t.push_back({n, id++});
    return t;
}
} // namespace

Console::Console()
{
    // Video (xrEngine/xr_ioc_cmd.cpp, Layers/xrRender/xrRender_console.cpp), with X-Ray's defaults.
    RegisterToken("renderer", Tokens({"renderer_r1", "renderer_r2a", "renderer_r2", "renderer_r2.5", "renderer_r3", "renderer_r4"}), 2);
    RegisterToken("_preset", Tokens({"Minimum", "Low", "Default", "High", "Extreme"}), 2);
    RegisterToken("vid_mode", Tokens({"1024x768", "1280x720", "1280x800", "1366x768", "1600x900", "1680x1050", "1920x1080", "2560x1440", "3840x2160"}), 6);
    RegisterBool("rs_fullscreen", true);
    RegisterFloat("rs_c_gamma", 1.0f, 0.5f, 1.5f);
    RegisterFloat("rs_c_brightness", 1.0f, 0.5f, 1.5f);
    RegisterFloat("rs_c_contrast", 1.0f, 0.5f, 1.5f);
    RegisterFloat("rs_vis_distance", 1.0f, 0.4f, 1.5f);
    RegisterFloat("r__geometry_lod", 1.2f, 0.1f, 3.0f);
    RegisterFloat("r__detail_density", 0.3f, 0.2f, 0.6f);
    RegisterInt("texture_lod", 1, 0, 4);
    RegisterInt("r__tf_aniso", 4, 1, 16);
    RegisterInt("r__supersample", 1, 1, 4);
    RegisterToken("r3_msaa", Tokens({"st_opt_off", "2x", "4x", "8x"}), 0);
    RegisterToken("r3_msaa_alphatest", Tokens({"st_opt_off", "st_opt_atest_msaa_dx10_0", "st_opt_atest_msaa_dx10_1"}), 0);
    RegisterBool("r3_msaa_opt", false);
    RegisterBool("r2_sun", true);
    RegisterToken("r2_sun_quality", Tokens({"st_opt_low", "st_opt_medium", "st_opt_high", "st_opt_ultra", "st_opt_extreme"}), 1);
    RegisterToken("r2_sun_shafts", Tokens({"st_opt_off", "st_opt_low", "st_opt_medium", "st_opt_high"}), 2);
    RegisterToken("r2_ssao_mode", Tokens({"disabled", "default", "hdao", "hbao"}), 1);
    RegisterToken("r2_ssao", Tokens({"st_opt_off", "st_opt_low", "st_opt_medium", "st_opt_high", "st_opt_ultra"}), 3);
    RegisterBool("r1_detail_textures", true);
    RegisterBool("r2_detail_bump", true);
    RegisterBool("r2_steep_parallax", false);
    RegisterBool("r3_dynamic_wet_surfaces", true);
    RegisterBool("r3_volumetric_smoke", true);
    RegisterFloat("r2_slight_fade", 1.0f, 0.2f, 1.0f);
    RegisterFloat("r2_ls_squality", 1.0f, 0.5f, 1.0f);
    RegisterBool("ai_use_torch_dynamic_lights", true);
    RegisterBool("rs_v_sync", false);
    RegisterBool("rs_refresh_60hz", false);
    RegisterBool("r2_soft_water", true);
    RegisterBool("r2_soft_particles", true);
    RegisterBool("r2_dof_enable", true);
    RegisterBool("r2_volumetric_lights", true);
    RegisterBool("r4_enable_tessellation", false);
    // Sound
    RegisterFloat("snd_volume_eff", 1.0f, 0.0f, 1.0f);
    RegisterFloat("snd_volume_music", 1.0f, 0.0f, 1.0f);
    RegisterToken("snd_device", Tokens({"OpenAL Soft"}), 0);
    RegisterBool("snd_efx", true);
    RegisterBool("g_dynamic_music", false);
    RegisterFloat("snd_volume_dyn_music", 1.0f, 0.0f, 1.0f); // Clear Sky Enhanced Edition's dynamic music volume (xrs_dyn_music)
    // Gameplay (xrGame/console_commands.cpp)
    RegisterToken("g_game_difficulty", Tokens({"gd_novice", "gd_stalker", "gd_veteran", "gd_master"}), 1);
    RegisterBool("hud_crosshair", true);
    RegisterBool("cl_dynamiccrosshair", true);
    RegisterBool("hud_weapon", true);
    RegisterBool("hud_crosshair_dist", false);
    RegisterBool("hud_info", true);
    RegisterBool("hud_draw", true);
    RegisterBool("g_crouch_toggle", false);
    RegisterBool("g_important_save", true);
    RegisterBool("g_always_run", true);
    RegisterBool("g_autopickup", true);
    // Controls
    RegisterFloat("mouse_sens", 0.12f, 0.001f, 0.6f);
    RegisterBool("mouse_invert", false);
    RegisterFloat("cam_inert", 0.0f, 0.0f, 1.0f);
}

void Console::RegisterBool(const std::string& name, bool value)
{
    Variable& v = variables[name];
    v.type = Type::Bool;
    v.value = value ? "1" : "0";
}

void Console::RegisterInt(const std::string& name, int value, int min, int max)
{
    Variable& v = variables[name];
    v.type = Type::Int;
    v.min = static_cast<float>(min);
    v.max = static_cast<float>(max);
    v.value = std::to_string(std::clamp(value, min, max));
}

void Console::RegisterFloat(const std::string& name, float value, float min, float max)
{
    Variable& v = variables[name];
    v.type = Type::Float;
    v.min = min;
    v.max = max;
    v.value = FloatText(std::clamp(value, min, max));
}

void Console::RegisterString(const std::string& name, const std::string& value)
{
    Variable& v = variables[name];
    v.type = Type::String;
    v.value = value;
}

void Console::RegisterToken(const std::string& name, const std::vector<ConsoleToken>& tokens, int value)
{
    Variable& v = variables[name];
    v.type = Type::Token;
    v.tokens = tokens;
    v.value.clear();
    for (const ConsoleToken& t : tokens)
        if (t.id == value)
            v.value = t.name;
    if (v.value.empty() && !tokens.empty())
        v.value = tokens.front().name;
}

void Console::SetTokens(const std::string& name, const std::vector<ConsoleToken>& tokens)
{
    Variable& v = variables[name];
    v.type = Type::Token;
    v.tokens = tokens;
    const bool kept = std::any_of(tokens.begin(), tokens.end(), [&](const ConsoleToken& t) { return t.name == v.value; });
    if (!kept)
        v.value = tokens.empty() ? std::string() : tokens.front().name;
}

bool Console::Has(const std::string& name) const { return variables.count(name) != 0; }

const Console::Variable* Console::Find(const std::string& name) const
{
    auto it = variables.find(name);
    return it == variables.end() ? nullptr : &it->second;
}

float Console::GetFloat(const std::string& name, float* min, float* max) const
{
    const Variable* v = Find(name);
    if (min)
        *min = v ? v->min : 0.0f;
    if (max)
        *max = v ? v->max : 1.0f;
    if (!v)
        return 0.0f;
    if (v->type == Type::Token)
        return static_cast<float>(GetTokenId(name));
    return static_cast<float>(std::atof(v->value.c_str()));
}

int Console::GetInt(const std::string& name, int* min, int* max) const
{
    float fmin, fmax;
    const float f = GetFloat(name, &fmin, &fmax);
    if (min)
        *min = static_cast<int>(fmin);
    if (max)
        *max = static_cast<int>(fmax);
    return static_cast<int>(std::lround(f));
}

bool Console::GetBool(const std::string& name) const
{
    const Variable* v = Find(name);
    if (!v)
        return false;
    const std::string s = ToLower(v->value);
    return s == "1" || s == "on" || s == "true" || s == "yes";
}

std::string Console::GetString(const std::string& name) const
{
    const Variable* v = Find(name);
    return v ? v->value : std::string();
}

std::string Console::GetToken(const std::string& name) const { return GetString(name); }

int Console::GetTokenId(const std::string& name) const
{
    const Variable* v = Find(name);
    if (!v)
        return -1;
    for (const ConsoleToken& t : v->tokens)
        if (t.name == v->value)
            return t.id;
    return -1;
}

const std::vector<ConsoleToken>* Console::GetTokens(const std::string& name) const
{
    const Variable* v = Find(name);
    return v && v->type == Type::Token ? &v->tokens : nullptr;
}

bool Console::Set(const std::string& name, const std::string& rawValue)
{
    auto it = variables.find(name);
    if (it == variables.end())
        return false;
    Variable& v = it->second;
    const std::string value = Trim(rawValue);
    std::string accepted;
    switch (v.type)
    {
    case Type::Bool:
    {
        const std::string s = ToLower(value);
        if (s == "1" || s == "on" || s == "true" || s == "yes")
            accepted = "1";
        else if (s == "0" || s == "off" || s == "false" || s == "no")
            accepted = "0";
        else
            return true; // X-Ray: "invalid syntax", the value stays
        break;
    }
    case Type::Int:
    {
        char* end = nullptr;
        const long n = std::strtol(value.c_str(), &end, 10);
        if (end == value.c_str())
            return true;
        accepted = std::to_string(std::clamp(static_cast<int>(n), static_cast<int>(v.min), static_cast<int>(v.max)));
        break;
    }
    case Type::Float:
    {
        char* end = nullptr;
        const float f = std::strtof(value.c_str(), &end);
        if (end == value.c_str())
            return true;
        accepted = FloatText(std::clamp(f, v.min, v.max));
        break;
    }
    case Type::String:
        accepted = value;
        break;
    case Type::Token:
    {
        for (const ConsoleToken& t : v.tokens)
            if (t.name == value)
                accepted = t.name;
        if (accepted.empty())
        {
            // By id too ("g_game_difficulty 2"), as the console takes it.
            char* end = nullptr;
            const long id = std::strtol(value.c_str(), &end, 10);
            if (end != value.c_str() && *end == '\0')
                for (const ConsoleToken& t : v.tokens)
                    if (t.id == static_cast<int>(id))
                        accepted = t.name;
        }
        if (accepted.empty())
            return true;
        break;
    }
    }
    if (accepted == v.value)
        return true;
    v.value = accepted;
    if (onChanged)
        onChanged(name);
    return true;
}

bool Console::Execute(const std::string& command)
{
    const std::string text = Trim(command);
    const auto space = text.find_first_of(" \t");
    const std::string name = space == std::string::npos ? text : text.substr(0, space);
    if (!Has(name))
        return false;
    if (space == std::string::npos)
        return true; // X-Ray prints the value; nothing to set
    Set(name, text.substr(space + 1));
    return true;
}

std::string Console::SaveText() const
{
    std::string out;
    for (const auto& [name, v] : variables)
        out += name + " " + v.value + "\n";
    return out;
}

void Console::LoadText(const std::string& text)
{
    std::istringstream in(text);
    std::string line;
    while (std::getline(in, line))
    {
        line = Trim(line);
        if (line.empty() || line[0] == ';' || line[0] == '/')
            continue;
        Execute(line);
    }
}
} // namespace noolith
