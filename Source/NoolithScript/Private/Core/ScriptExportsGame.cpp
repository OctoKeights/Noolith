// Game time (xrGame/xr_time.cpp, date_time.cpp: game.CTime, game.time, game.get_game_time), the
// console (xrEngine/XR_IOConsole: get_console) and the file system (xrCore/LocatorAPI: getFS) as
// the scripts see them.

#include "Compiler.h"

#include "LuaInclude.h"
#include "ScriptCore.h"

#include "NoolithData/Ini.h"
#include "NoolithData/Paths.h"
#include "NoolithData/SavedGame.h"
#include "NoolithData/Ui/UiCore.h"

#include <algorithm>
#include <cctype>
#include <cstdio>
#include <ctime>
#include <filesystem>
#include <cstring>
#include <map>
#include <memory>
#include <set>

namespace noolith::script
{
namespace
{
// date_time.cpp: milliseconds since 1 January of year 1.
uint64_t GenerateTime(uint32_t years, uint32_t months, uint32_t days, uint32_t hours, uint32_t minutes, uint32_t seconds, uint32_t ms = 0)
{
    const uint64_t extra = ((years % 400 == 0) || ((years % 4 == 0) && (years % 100 != 0))) ? 1 : 0;
    const uint64_t y1 = uint64_t(years) - 1;
    uint64_t r = y1 * 365 + y1 / 4 - y1 / 100 + y1 / 400;
    const uint32_t monthDays[] = {31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30};
    for (uint32_t m = 1; m < months && m <= 11; ++m)
        r += monthDays[m - 1] + (m == 2 ? extra : 0);
    r += uint64_t(days) - 1;
    r = r * 24 + hours;
    r = r * 60 + minutes;
    r = r * 60 + seconds;
    return r * 1000 + ms;
}

void SplitTime(uint64_t time, uint32_t& years, uint32_t& months, uint32_t& days, uint32_t& hours, uint32_t& minutes, uint32_t& seconds, uint32_t& ms)
{
    ms = uint32_t(time % 1000);
    time /= 1000;
    seconds = uint32_t(time % 60);
    time /= 60;
    minutes = uint32_t(time % 60);
    time /= 60;
    hours = uint32_t(time % 24);
    time /= 24;
    const uint64_t p0 = time / (400 * 365 + 100 - 4 + 1);
    time -= p0 * (400 * 365 + 100 - 4 + 1);
    const uint64_t p1 = time / (100 * 365 + 25 - 1);
    time -= p1 * (100 * 365 + 25 - 1);
    const uint64_t p2 = time / (4 * 365 + 1);
    time -= p2 * (4 * 365 + 1);
    const uint64_t p3 = std::min<uint64_t>(time / 365, 3);
    time -= p3 * 365;
    years = uint32_t(400 * p0 + 100 * p1 + 4 * p2 + p3 + 1);
    ++time;
    const uint64_t extra = ((years % 400 == 0) || ((years % 4 == 0) && (years % 100 != 0))) ? 1 : 0;
    const uint64_t monthDays[] = {31, 28 + extra, 31, 30, 31, 30, 31, 31, 30, 31, 30};
    months = 1;
    for (uint64_t d : monthDays)
    {
        if (time <= d)
            break;
        time -= d;
        ++months;
    }
    days = uint32_t(time);
}

// xrTime (game.CTime)
struct xrTime
{
    uint64_t m_time = 0;
    xrTime() = default;
    explicit xrTime(uint64_t t) : m_time(t) {}

    bool operator<(const xrTime& o) const { return m_time < o.m_time; }
    bool operator>(const xrTime& o) const { return m_time > o.m_time; }
    bool operator>=(const xrTime& o) const { return m_time >= o.m_time; }
    bool operator<=(const xrTime& o) const { return m_time <= o.m_time; }
    bool operator==(const xrTime& o) const { return m_time == o.m_time; }
    xrTime operator+(const xrTime& o) const { return xrTime(m_time + o.m_time); }
    xrTime operator-(const xrTime& o) const { return xrTime(m_time > o.m_time ? m_time - o.m_time : 0); }

    void add(const xrTime& o) { m_time += o.m_time; }
    void sub(const xrTime& o) { m_time = *this > o ? m_time - o.m_time : 0; }
    void setHMS(int h, int m, int s) { m_time = GenerateTime(1, 1, 1, h, m, s); }
    void setHMSms(int h, int m, int s, int ms) { m_time = GenerateTime(1, 1, 1, h, m, s, ms); }
    void set(int y, int mo, int d, int h, int mi, int s, int ms) { m_time = GenerateTime(y, mo, d, h, mi, s, ms); }
    void get(uint32_t& y, uint32_t& mo, uint32_t& d, uint32_t& h, uint32_t& mi, uint32_t& s, uint32_t& ms) const
    {
        SplitTime(m_time, y, mo, d, h, mi, s, ms);
    }
    float diffSec(const xrTime& o) const
    {
        if (*this > o)
            return float(m_time - o.m_time) / 1000.0f;
        return -float(o.m_time - m_time) / 1000.0f;
    }
    // InventoryUtilities::GetTimeAsString / GetDateAsString (the formats the PDA shows)
    luabind::string timeToString(int mode) const
    {
        uint32_t y, mo, d, h, mi, s, ms;
        get(y, mo, d, h, mi, s, ms);
        char text[64];
        switch (mode)
        {
        case 0: std::snprintf(text, sizeof text, "%02u", h); break;
        case 1: std::snprintf(text, sizeof text, "%02u:%02u", h, mi); break;
        case 2: std::snprintf(text, sizeof text, "%02u:%02u:%02u", h, mi, s); break;
        default: std::snprintf(text, sizeof text, "%02u:%02u:%02u %03u", h, mi, s, ms); break;
        }
        return text;
    }
    luabind::string dateToString(int mode) const
    {
        uint32_t y, mo, d, h, mi, s, ms;
        get(y, mo, d, h, mi, s, ms);
        char text[64];
        switch (mode)
        {
        case 2: std::snprintf(text, sizeof text, "%04u", y); break;
        case 1: std::snprintf(text, sizeof text, "%02u.%04u", mo, y); break;
        default: std::snprintf(text, sizeof text, "%02u.%02u.%04u", d, mo, y); break;
        }
        return text;
    }
};

void GetTime(const xrTime* self, uint32_t& y, uint32_t& mo, uint32_t& d, uint32_t& h, uint32_t& mi, uint32_t& s, uint32_t& ms)
{
    self->get(y, mo, d, h, mi, s, ms);
}

// The console (CConsole): variables with the game's defaults; commands are logged.
class Console
{
public:
    explicit Console(Engine& inEngine) : engine(inEngine) {}
    void execute(const char* command) { engine.ExecuteConsole(command ? command : ""); }
    void execute_script(const char* file) { execute(file); }
    void execute_deferred(const char* command) { execute(command); }
    void show() {}
    void hide() {}
    float get_float(const char* name) const { return Known(name) ? engine.GetConsole().GetFloat(name) : 0.0f; }
    int get_integer(const char* name) const { return Known(name) ? engine.GetConsole().GetInt(name) : 0; }
    bool get_bool(const char* name) const { return Known(name) && engine.GetConsole().GetBool(name); }
    const char* get_string(const char* name) const { return Known(name) ? engine.Keep(engine.GetConsole().GetString(name)) : ""; }
    const char* get_token(const char* name) const { return Known(name) ? engine.Keep(engine.GetConsole().GetToken(name)) : ""; }

private:
    bool Known(const char* name) const
    {
        if (name && engine.GetConsole().Has(name))
            return true;
        engine.ReportMissing(std::string("console variable ") + (name ? name : "?"));
        return false;
    }

    Engine& engine;
};

// The file system (CLocatorAPI): the game's path aliases over the converted data folder. The
// converter keeps the game's folders: sounds (.ogg) and anims (.anm, .ppe) are copied as they are,
// textures (.dds) become .ntex files and models (.ogf) .nmesh, their motions (.omf) .nanim, next
// to where they were. A file asked for by its game name is found by the name it has now.
struct FsFile
{
    luabind::string name;
    uint32_t size_real = 0, size_compressed = 0, modif = 0;
};

// FS_item and the file lists (xrGame/fs_registrator_script.cpp).
struct FsItem
{
    std::string name;
    uint32_t size = 0, modif = 0;
    luabind::string NameFull() const { return name.c_str(); }
    luabind::string NameShort() const { return name.c_str(); }
    uint32_t Size() const { return size; }
    luabind::string Modif() const
    {
        const std::time_t t = modif;
        const std::tm* tm = std::localtime(&t);
        return tm ? std::asctime(tm) : "";
    }
    luabind::string ModifDigitOnly() const
    {
        const std::time_t t = modif;
        const std::tm* tm = std::localtime(&t);
        char buffer[64] = {};
        if (tm)
            std::snprintf(buffer, sizeof(buffer), "%02d/%02d/%4d %02d:%02d", tm->tm_mday, tm->tm_mon + 1, tm->tm_year + 1900, tm->tm_hour, tm->tm_min);
        return buffer;
    }
};

struct FsFileListEx
{
    std::vector<FsItem> items;
    uint32_t Size() const { return static_cast<uint32_t>(items.size()); }
    FsItem GetAt(uint32_t i) const { return i < items.size() ? items[i] : FsItem(); }
    void Sort(uint32_t mode)
    {
        auto by = [this](auto less) { std::stable_sort(items.begin(), items.end(), less); };
        switch (mode)
        {
        case 0: by([](const FsItem& a, const FsItem& b) { return a.name < b.name; }); break;
        case 1: by([](const FsItem& a, const FsItem& b) { return b.name < a.name; }); break;
        case 2: by([](const FsItem& a, const FsItem& b) { return a.size < b.size; }); break;
        case 3: by([](const FsItem& a, const FsItem& b) { return b.size < a.size; }); break;
        case 4: by([](const FsItem& a, const FsItem& b) { return a.modif < b.modif; }); break;
        default: by([](const FsItem& a, const FsItem& b) { return b.modif < a.modif; }); break;
        }
    }
};

struct FsFileList
{
    std::vector<std::string> names;
    uint32_t Size() const { return static_cast<uint32_t>(names.size()); }
    luabind::string GetAt(uint32_t i) const { return i < names.size() ? names[i].c_str() : ""; }
    void Free() { names.clear(); }
};

class FileSystem
{
public:
    explicit FileSystem(Engine& inEngine) : engine(inEngine) {}

    std::string Root(const char* alias) const
    {
        const std::string a = alias ? alias : "";
        const std::string& d = engine.DataDir();
        if (a == "$game_sounds$")
            return d + "/sounds/";
        if (a == "$game_config$")
            return engine.ConfigDir() + "/";
        if (a == "$game_scripts$")
            return d + "/scripts/";
        if (a == "$game_textures$")
            return d + "/textures/";
        if (a == "$game_meshes$")
            return d + "/meshes/";
        if (a == "$game_levels$")
            return d + "/levels/";
        if (a == "$game_spawn$")
            return d + "/spawns/";
        if (a == "$game_anims$")
            return d + "/anims/";
        if (a == "$game_saves$")
            return SavesRoot();
        if (a == "$game_data$" || a == "$fs_root$" || a == "$app_data_root$")
            return d + "/";
        return std::string();
    }
    static std::string Join(const std::string& root, const char* file)
    {
        std::string f = file ? file : "";
        std::replace(f.begin(), f.end(), '\\', '/');
        return root + f;
    }
    // The name the converter gave a file of the game (".../textures/act/act_body.dds" -> ".../textures/act/act_body.ntex").
    static std::string Converted(const std::string& path)
    {
        static const char* const renamed[][2] = {{".dds", ".ntex"}, {".ogf", ".nmesh"}, {".omf", ".nanim"}};
        const size_t dot = path.find_last_of('.');
        if (dot == std::string::npos || path.find('/', dot) != std::string::npos)
            return path;
        std::string extension = path.substr(dot);
        std::transform(extension.begin(), extension.end(), extension.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        for (const auto& r : renamed)
            if (extension == r[0])
                return path.substr(0, dot) + r[1];
        return path;
    }

    // exist(alias, file): the file's description, or nil
    FsFile* exist(const char* alias, const char* file)
    {
        const std::string root = Root(alias);
        if (root.empty())
        {
            engine.ReportMissing(std::string("FS path alias ") + (alias ? alias : "?"));
            return nullptr;
        }
        return Find(Join(root, file), file);
    }
    FsFile* exist(const char* path)
    {
        std::string p = path ? path : "";
        std::replace(p.begin(), p.end(), '\\', '/');
        return Find(p, path);
    }
    // update_path(alias, file): where the file is, by the name the converter gave it (a model's
    // .nmesh, a texture's .ntex), as exist finds it.
    luabind::string update_path(const char* alias, const char* file) const { return Converted(Join(Root(alias), file)).c_str(); }

    std::string SavesRoot() const
    {
        std::string dir = engine.GetHost().SavesDir();
        if (dir.empty())
            dir = engine.DataDir() + "/saves";
        std::replace(dir.begin(), dir.end(), '\\', '/');
        if (dir.back() != '/')
            dir += '/';
        return dir;
    }

    // file_list_open_ex(alias, flags, mask): the files of a folder (FS_ListFiles; FS_ClampExt drops
    // the extensions), with their sizes and times, for the load and save dialogs.
    FsFileListEx file_list_open_ex(const char* alias, uint32_t flags, const char* mask) const
    {
        FsFileListEx list;
        const std::string root = Root(alias);
        if (root.empty() || !(flags & 1))
            return list;
        for (const SavedGameFile& f : ListSavedGames(PathFromUtf8(root), mask ? mask : "*"))
        {
            FsItem item;
            item.name = (flags & 4) ? f.name.substr(0, f.name.find_last_of('.')) : f.name;
            item.size = static_cast<uint32_t>(f.size);
            item.modif = static_cast<uint32_t>(f.modified);
            list.items.push_back(item);
        }
        return list;
    }
    FsFileList file_list_open(const char* alias, uint32_t flags) const { return file_list_open2(alias, "", flags); }
    FsFileList file_list_open2(const char* alias, const char* folder, uint32_t flags) const
    {
        FsFileList list;
        std::string root = Root(alias);
        if (root.empty() || !(flags & 1))
            return list;
        if (folder && *folder)
            root = Join(root, folder) + "/";
        for (const SavedGameFile& f : ListSavedGames(PathFromUtf8(root), "*"))
            list.names.push_back((flags & 4) ? f.name.substr(0, f.name.find_last_of('.')) : f.name);
        return list;
    }
    // file_delete(alias, file): only in the saves folder (the converted data stays as converted).
    void file_delete(const char* alias, const char* file)
    {
        if (std::string(alias ? alias : "") != "$game_saves$" || !file || !*file)
            return;
        std::error_code ec;
        std::filesystem::remove(PathFromUtf8(Join(SavesRoot(), file)), ec);
        files.erase(Join(SavesRoot(), file));
    }
    void file_delete_path(const char* path)
    {
        std::string p = path ? path : "";
        std::replace(p.begin(), p.end(), '\\', '/');
        if (p.rfind(SavesRoot(), 0) != 0)
            return;
        std::error_code ec;
        std::filesystem::remove(PathFromUtf8(p), ec);
        files.erase(p);
    }

private:
    // A file found is described once (CLocatorAPI keeps one description per file); one that isn't
    // there is looked for again next time.
    FsFile* Find(const std::string& path, const char* name)
    {
        const std::string converted = Converted(path);
        auto it = files.find(converted);
        if (it != files.end())
            return &it->second;
        if (!engine.GetHost().FileExists(converted))
            return nullptr;
        FsFile& file = files[converted];
        file.name = name ? name : "";
        return &file;
    }

    Engine& engine;
    std::map<std::string, FsFile> files; // by path (the converted name)
};

// A saved game as the load dialog shows it (CSavedGameWrapper).
class SavedGameWrapper
{
public:
    explicit SavedGameWrapper(const char* name) { Read(name ? name : "", &save); }

    /** The file of a saved game by its name (no extension), read into out; false if it isn't one. */
    static bool Read(const std::string& name, SavedGame* out)
    {
        Engine* engine = Engine::Current();
        if (!engine || name.empty())
            return false;
        std::string dir = engine->DataDir();
        while (!dir.empty() && (dir.back() == '/' || dir.back() == '\\'))
            dir.pop_back();
        const std::string game = PathToUtf8(PathFromUtf8(dir).filename());
        const std::string file = FileSystem(*engine).SavesRoot() + name + SavedGameExtension(game);
        SavedGame read;
        if (!read.Read(PathFromUtf8(file)))
            return false;
        if (out)
            *out = read;
        return true;
    }

    xrTime game_time() const { return xrTime(save.gameTime); }
    int level_id() const { return 0; }
    luabind::string level_name() const { return save.level.c_str(); }
    float actor_health() const { return static_cast<float>(save.actorHealth); }

private:
    SavedGame save;
};

xrTime GameTime(lua_State* L)
{
    Engine* engine = Engine::Get(L);
    return xrTime(engine ? engine->GetHost().GameTime() : 0);
}

// Clear Sky Enhanced Edition's xr_sound_impl: its engine took over xr_sound.script's work (the
// themes of script_sound.ltx, who says what, the looped sounds), and its scripts call it. People's
// sounds aren't played yet, so a sound asked for ends at the person's next update (the scripts
// waiting on sound_end and theme_end go on), nothing counts as playing, the looped sounds do
// nothing, and the saves hold nothing of it.
struct XrSoundImpl
{
    std::set<uint16_t> asked; // people asked to say something since their last update
    std::unique_ptr<Ini> themes;
    bool themesRead = false;
};

XrSoundImpl* SoundImplOf(lua_State* L)
{
    Engine* e = Engine::Get(L);
    if (!e)
        return nullptr;
    std::shared_ptr<void>& kept = e->Singleton("xr_sound_impl");
    if (!kept)
        kept = std::make_shared<XrSoundImpl>();
    return static_cast<XrSoundImpl*>(kept.get());
}

// set_sound_play_impl(npc, npc_id, actor, sound, faction, point): the sound object it plays (none yet).
int SoundImplPlay(lua_State* L)
{
    const char* sound = lua_tostring(L, 4);
    if (XrSoundImpl* impl = SoundImplOf(L); impl && lua_isnumber(L, 2) && sound && std::strcmp(sound, "nil") != 0)
        impl->asked.insert(static_cast<uint16_t>(lua_tointeger(L, 2)));
    lua_pushnil(L);
    return 1;
}

// update_impl(npc, npc_id): -1 nothing to tell, 0 the theme ended (and its sound), 1 a sound ended.
int SoundImplUpdate(lua_State* L)
{
    XrSoundImpl* impl = SoundImplOf(L);
    const bool ended = impl && lua_isnumber(L, 2) && impl->asked.erase(static_cast<uint16_t>(lua_tointeger(L, 2))) > 0;
    lua_pushinteger(L, ended ? 0 : -1);
    return 1;
}

// destroy_npc_sound_impl(npc_id): the person is gone.
int SoundImplForget(lua_State* L)
{
    if (XrSoundImpl* impl = SoundImplOf(L); impl && lua_isnumber(L, 1))
        impl->asked.erase(static_cast<uint16_t>(lua_tointeger(L, 1)));
    return 0;
}

// start_game_callback_impl: a new game.
int SoundImplStart(lua_State* L)
{
    if (XrSoundImpl* impl = SoundImplOf(L))
        impl->asked.clear();
    return 0;
}

// theme_exists(name): a theme of script_sound.ltx (its sections).
int SoundImplThemeExists(lua_State* L)
{
    XrSoundImpl* impl = SoundImplOf(L);
    const char* name = lua_tostring(L, 1);
    if (impl && !impl->themesRead)
    {
        impl->themesRead = true;
        if (Engine* e = Engine::Get(L))
            impl->themes = e->OpenConfig("misc\\script_sound.ltx");
    }
    lua_pushboolean(L, impl && impl->themes && name && impl->themes->SectionExist(name));
    return 1;
}

// sound_exists(npc or npc_id): whether it is saying something.
int SoundImplNotPlaying(lua_State* L)
{
    lua_pushboolean(L, 0);
    return 1;
}

int SoundImplNothing(lua_State*) { return 0; }

void ExportXrSoundImpl(lua_State* L)
{
    struct Function
    {
        const char* name;
        lua_CFunction function;
    };
    static const Function kFunctions[] = {
        {"set_sound_play_impl", &SoundImplPlay},
        {"update_impl", &SoundImplUpdate},
        {"destroy_npc_sound_impl", &SoundImplForget},
        {"start_game_callback_impl", &SoundImplStart},
        {"theme_exists", &SoundImplThemeExists},
        {"sound_exists", &SoundImplNotPlaying},
        {"init_npc_sound_impl", &SoundImplNothing},
        {"load_sound_impl", &SoundImplNothing},
        {"stop_sounds_by_id_impl", &SoundImplNothing},
        {"reset_sound", &SoundImplNothing},
        {"reset_theme", &SoundImplNothing},
        {"play_sound_looped_impl", &SoundImplNothing},
        {"stop_sound_looped_impl", &SoundImplNothing},
        {"set_volume_sound_looped_impl", &SoundImplNothing},
        {"play_all_sound_looped_impl", &SoundImplNothing},
        {"actor_save_impl", &SoundImplNothing},
        {"actor_load_impl", &SoundImplNothing},
        {"save_npc_impl", &SoundImplNothing},
        {"load_npc_impl", &SoundImplNothing},
    };
    lua_newtable(L);
    for (const Function& f : kFunctions)
    {
        lua_pushcfunction(L, f.function);
        lua_setfield(L, -2, f.name);
    }
    lua_setglobal(L, "xr_sound_impl");
}
} // namespace

uint64_t XrayGenerateTime(uint32_t y, uint32_t mo, uint32_t d, uint32_t h, uint32_t mi, uint32_t s, uint32_t ms)
{
    return GenerateTime(y, mo, d, h, mi, s, ms);
}

void XraySplitTime(uint64_t time, uint32_t& y, uint32_t& mo, uint32_t& d, uint32_t& h, uint32_t& mi, uint32_t& s, uint32_t& ms)
{
    SplitTime(time, y, mo, d, h, mi, s, ms);
}

void ExportGame(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    lua_State* L = engine.State();
    ExportXrSoundImpl(L);
    // Shadow of Chernobyl's actor_stats (CActorStatisticMgr; add_human_to_top_list for the ranking).
    module(L, "actor_stats")
    [
        def("add_points", +[](lua_State* state, const char* section, const char* detail, int count, int points) {
            if (Engine* e = Engine::Get(state))
            {
                // SStatSectionData::AddData: the count, and its points at the price given.
                Engine::StatDetail& d = e->ActorStatistics()[section ? section : ""][detail ? detail : ""];
                d.count += count;
                d.points += count * points;
            }
        }),
        def("get_points", +[](lua_State* state, const char* section) -> int {
            Engine* e = Engine::Get(state);
            if (!e)
                return 0;
            // GetSectionPoints: "totals" adds up every section.
            const std::string key = section ? section : "";
            int total = 0;
            for (const auto& [name, details] : e->ActorStatistics())
                if (key == "totals" || name == key)
                    for (const auto& [detail, d] : details)
                        total += d.points;
            return total;
        }),
        def("add_to_ranking", +[](lua_State* state, int id) {
            if (Engine* e = Engine::Get(state))
                e->Ranking().insert(static_cast<uint16_t>(id));
        }),
        def("remove_from_ranking", +[](lua_State* state, int id) {
            if (Engine* e = Engine::Get(state))
                e->Ranking().erase(static_cast<uint16_t>(id));
        })
    ];
    module(L, "game")
    [
        class_<xrTime>("CTime")
            .enum_("date_format")[value("DateToDay", 0), value("DateToMonth", 1), value("DateToYear", 2)]
            .enum_("time_format")[value("TimeToHours", 0), value("TimeToMinutes", 1), value("TimeToSeconds", 2), value("TimeToMilisecs", 3)]
            .def(constructor<>())
            .def(constructor<const xrTime&>())
            .def(const_self < xrTime())
            .def(const_self <= xrTime())
            .def(const_self == xrTime())
            .def(self + xrTime())
            .def(self - xrTime())
            .def("diffSec", &xrTime::diffSec)
            .def("add", &xrTime::add)
            .def("sub", &xrTime::sub)
            .def("setHMS", &xrTime::setHMS)
            .def("setHMSms", &xrTime::setHMSms)
            .def("set", &xrTime::set)
            .def("get", &GetTime, policy_list<out_value<2>, out_value<3>, out_value<4>, out_value<5>, out_value<6>, out_value<7>, out_value<8>>())
            .def("dateToString", &xrTime::dateToString)
            .def("timeToString", &xrTime::timeToString),
        def("time", +[](lua_State* state) -> uint32_t { return static_cast<uint32_t>(GameTime(state).m_time & 0xFFFFFFFFu); }),
        def("get_game_time", &GameTime),
        // CStringTable::translate: the game's text for an id (configs/text), or the id itself.
        // The sequences of game_tutorials.xml (CUISequencer).
        def("start_tutorial", +[](lua_State* state, const char* name) {
            if (Engine* e = Engine::Get(state))
                e->StartTutorial(name ? name : "");
        }),
        def("stop_tutorial", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->StopTutorial();
        }),
        def("has_active_tutorial", +[](lua_State* state) -> bool {
            Engine* e = Engine::Get(state);
            return e && e->HasActiveTutorial();
        }),
        def("translate_string", +[](lua_State* state, const char* id) -> luabind::string {
            Engine* e = Engine::Get(state);
            const std::string key = id ? id : "";
            return e ? e->UiContext().strings.Translate(key).c_str() : key.c_str();
        })
    ];
    module(L)
    [
        class_<Console>("CConsole")
            .def("execute", &Console::execute)
            .def("execute_script", &Console::execute_script)
            .def("execute_deferred", &Console::execute_deferred)
            .def("show", &Console::show)
            .def("hide", &Console::hide)
            .def("get_float", &Console::get_float)
            .def("get_integer", &Console::get_integer)
            .def("get_bool", &Console::get_bool)
            .def("get_string", &Console::get_string)
            .def("get_token", &Console::get_token),
        // IsDynamicMusic: the g_dynamic_music option (psActorFlags' AF_DYNAMIC_MUSIC).
        def("IsDynamicMusic", +[](lua_State* state) -> bool {
            Engine* e = Engine::Get(state);
            return e && e->GetConsole().GetBool("g_dynamic_music");
        }),
        def("get_console", +[](lua_State* state) -> Console* {
            Engine* e = Engine::Get(state);
            std::shared_ptr<void>& kept = e->Singleton("console");
            if (!kept)
                kept = std::make_shared<Console>(*e);
            return static_cast<Console*>(kept.get());
        }),
        class_<FsFile>("fs_file")
            .def_readonly("name", &FsFile::name)
            .def_readonly("size_real", &FsFile::size_real)
            .def_readonly("size_compressed", &FsFile::size_compressed)
            .def_readonly("modif", &FsFile::modif),
        class_<FileSystem>("FS")
            .enum_("FS_sort_mode")[value("FS_sort_by_name_up", 0), value("FS_sort_by_name_down", 1), value("FS_sort_by_size_up", 2),
                value("FS_sort_by_size_down", 3), value("FS_sort_by_modif_up", 4), value("FS_sort_by_modif_down", 5)]
            .enum_("FS_List")[value("FS_ListFiles", 1), value("FS_ListFolders", 2), value("FS_ClampExt", 4), value("FS_RootOnly", 8)]
            .def("exist", (FsFile * (FileSystem::*)(const char*, const char*))(&FileSystem::exist))
            .def("exist", (FsFile * (FileSystem::*)(const char*))(&FileSystem::exist))
            .def("update_path", &FileSystem::update_path)
            .def("file_list_open_ex", &FileSystem::file_list_open_ex)
            .def("file_list_open", &FileSystem::file_list_open)
            .def("file_list_open", &FileSystem::file_list_open2)
            .def("file_delete", &FileSystem::file_delete)
            .def("file_delete", &FileSystem::file_delete_path),
        class_<FsItem>("FS_item")
            .def("NameFull", &FsItem::NameFull)
            .def("NameShort", &FsItem::NameShort)
            .def("Size", &FsItem::Size)
            .def("ModifDigitOnly", &FsItem::ModifDigitOnly)
            .def("Modif", &FsItem::Modif),
        class_<FsFileListEx>("FS_file_list_ex")
            .def("Size", &FsFileListEx::Size)
            .def("GetAt", &FsFileListEx::GetAt)
            .def("Sort", &FsFileListEx::Sort),
        class_<FsFileList>("FS_file_list")
            .def("Size", &FsFileList::Size)
            .def("GetAt", &FsFileList::GetAt)
            .def("Free", &FsFileList::Free),
        // CSavedGameWrapper (xrGame/saved_game_wrapper_script.cpp): a saved game's level, time and health.
        class_<SavedGameWrapper>("CSavedGameWrapper")
            .def(constructor<const char*>())
            .def("game_time", &SavedGameWrapper::game_time)
            .def("level_id", &SavedGameWrapper::level_id)
            .def("level_name", &SavedGameWrapper::level_name)
            .def("actor_health", &SavedGameWrapper::actor_health),
        def("valid_saved_game", +[](const char* name) { return SavedGameWrapper::Read(name ? name : "", nullptr); }),
        def("getFS", +[](lua_State* state) -> FileSystem* {
            Engine* e = Engine::Get(state);
            std::shared_ptr<void>& kept = e->Singleton("fs");
            if (!kept)
                kept = std::make_shared<FileSystem>(*e);
            return static_cast<FileSystem*>(kept.get());
        })
    ];
}
} // namespace noolith::script
