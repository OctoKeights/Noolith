/*
 * noolith.h: the game core's C interface (Rust/noolith-ffi), which Unreal links.
 * See docs/RUST_REWRITE.md, "Stage 7: the C interface".
 *
 * - Plain functions named noolith_<part>_<what> over opaque handles. A handle is given back
 *   with its _free; one handed out by another keeps what it needs alive, so handles may be
 *   freed in any order.
 * - Text is bytes (NoolithStr), as the games have them: Windows-1251 or UTF-8. Paths on disk
 *   are UTF-8. Text coming out lives in the handle it came from until the next call on that
 *   handle that gives text: copy it straight away. Text handed to a callback lives for the
 *   call.
 * - A function that can fail returns false or a null handle; noolith_last_error() says why
 *   (per thread).
 * - Positions are X-Ray's: left-handed, Y up, metres.
 * - The library calls LuaJIT (OpenXRay's fork) and doesn't carry it: a program linking the
 *   library links LuaJIT too, as Unreal's NoolithScript module does (it compiles LuaJIT and
 *   exports its API).
 */
#ifndef NOOLITH_H
#define NOOLITH_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The interface's version: changes when a function or struct here changes. */
#define NOOLITH_VERSION 2
uint32_t noolith_version(void);

/* ---- the conventions ------------------------------------------------------------------- */

/* Bytes: text as the games have it, or a file's contents. data may be null when size is 0. */
typedef struct NoolithStr
{
    const char* data;
    size_t size;
} NoolithStr;

/* Why the last call on this thread that failed failed (empty if none has). */
NoolithStr noolith_last_error(void);

/* A place for bytes the host hands the core (a file it reads for it): set it with this. */
typedef struct NoolithBuffer NoolithBuffer;
void noolith_buffer_set(NoolithBuffer* buffer, NoolithStr bytes);

/* A list handed out one item at a time. */
typedef void (*NoolithEachStr)(void* user, NoolithStr text);

/* ---- Ini: X-Ray's config reader (CInifile) --------------------------------------------- */

typedef struct NoolithIni NoolithIni;

/* Where a config's #includes are read from: the host's files. */
typedef struct NoolithFiles
{
    void* user;
    /* A file's bytes into out (noolith_buffer_set); false if there is none. Paths use '/'. */
    bool (*read)(void* user, NoolithStr path, NoolithBuffer* out);
    /* The names of the files in a folder matching a wildcard ("*.ltx"), each through each. */
    void (*list)(void* user, NoolithStr folder, NoolithStr mask, NoolithEachStr each, void* each_user);
} NoolithFiles;

/* A config file on disk (a missing file gives an empty config, as X-Ray). */
NoolithIni* noolith_ini_open_disk(NoolithStr path);
/* A config file read through the host's files (files null: includes find nothing). */
NoolithIni* noolith_ini_open(NoolithStr path, const NoolithFiles* files);
/* A config from text, its #includes relative to folder: from disk if files is null. */
NoolithIni* noolith_ini_parse(NoolithStr text, NoolithStr folder, const NoolithFiles* files);
NoolithIni* noolith_ini_new(void);
NoolithIni* noolith_ini_copy(const NoolithIni* ini);
void noolith_ini_free(NoolithIni* ini);

NoolithStr noolith_ini_file_name(const NoolithIni* ini);
bool noolith_ini_section_exist(const NoolithIni* ini, NoolithStr section);
bool noolith_ini_line_exist(const NoolithIni* ini, NoolithStr section, NoolithStr line);
uint32_t noolith_ini_line_count(const NoolithIni* ini, NoolithStr section);
uint32_t noolith_ini_section_count(const NoolithIni* ini);
/* The sections' names, sorted (lower case). */
bool noolith_ini_each_section(const NoolithIni* ini, NoolithEachStr each, void* user);
/* A section's lines in order: name, value, and whether it has one (a line with none is nil
   to the scripts). False if there is no such section. */
typedef void (*NoolithEachLine)(void* user, NoolithStr name, NoolithStr value, bool has_value);
bool noolith_ini_each_line(const NoolithIni* ini, NoolithStr section, NoolithEachLine each, void* user);
/* A line's value; false if the section or the line isn't there, or the line has no value.
   value may be null. */
bool noolith_ini_read_string(const NoolithIni* ini, NoolithStr section, NoolithStr line, NoolithStr* value);
/* The line at index of a section; false if there is none. The out pointers may be null. */
bool noolith_ini_read_line(const NoolithIni* ini, NoolithStr section, int32_t index, NoolithStr* name, NoolithStr* value, bool* has_value);
bool noolith_ini_write_string(NoolithIni* ini, NoolithStr section, NoolithStr line, NoolithStr value);
bool noolith_ini_remove_line(NoolithIni* ini, NoolithStr section, NoolithStr line);
/* X-Ray's true: on, yes, true or 1. */
bool noolith_ini_is_bool(NoolithStr value);

/* ---- the script engine ------------------------------------------------------------------ */

/* The engine belongs to the thread that made it. The host's functions are called while the
   engine works and must not call the engine back. */
typedef struct NoolithEngine NoolithEngine;

enum
{
    NOOLITH_LOG_DETAIL = 0,
    NOOLITH_LOG_INFO = 1,
    NOOLITH_LOG_WARNING = 2,
    NOOLITH_LOG_ERROR = 3
};

/* noolith_engine_new's flags. ASSUME_SOUNDS: a sound the data hasn't got is taken as present
   (its first file, for a numbered set): for tools run without the sound archives. */
enum
{
    NOOLITH_ENGINE_ASSUME_SOUNDS = 1
};

/* The camera of the frame being drawn (unit axes; fov vertical, in degrees). */
typedef struct NoolithCamera
{
    float position[3];
    float direction[3];
    float top[3];
    float right[3];
    float fov;
    uint32_t width;
    uint32_t height;
} NoolithCamera;

/* A sound the scripts play (sound_object). */
typedef struct NoolithSound
{
    NoolithStr name;          /* under sounds\, no extension */
    const NoolithStr* tails;  /* played one after another once it ends */
    size_t tail_count;
    bool positioned;          /* at position, else 2D */
    float position[3];
    bool looped;
    float delay;              /* seconds before it starts */
    float volume;             /* times the file's own */
    float frequency;
    float min_distance;       /* metres; 0: the file's own */
    float max_distance;
} NoolithSound;

/* What the engine asks the front end. Any function may be null: the engine then does without,
   as said beside it. Files are read from disk by the engine itself (the configs kept once
   read). Buffers are filled with noolith_buffer_set. */
typedef struct NoolithScriptHost
{
    void* user;
    void (*log)(void* user, int32_t level, NoolithStr text);              /* null: nothing logged */
    uint32_t (*time_global)(void* user);                                  /* ms; null: the engine's clock (noolith_engine_advance) */
    uint64_t (*game_time)(void* user);                                    /* ms; null: alife.ltx's start_date, the days gone by, time_of_day */
    float (*time_of_day)(void* user);                                     /* seconds; null: 9:00 */
    bool (*camera)(void* user, NoolithCamera* out);                       /* false: none yet */
    bool (*execute_console)(void* user, NoolithStr command);              /* a command the engine doesn't answer; true if taken */
    void (*console_variable_changed)(void* user, NoolithStr name, NoolithStr value);
    bool (*read_user_config)(void* user, NoolithBuffer* out);             /* user.ltx's text */
    void (*write_user_config)(void* user, NoolithStr text);
    bool (*saves_dir)(void* user, NoolithBuffer* out);                    /* UTF-8; null: <game data>/saves */
    void (*play_ui_sound)(void* user, NoolithStr sound);
    bool (*texture_size)(void* user, NoolithStr texture, float* width, float* height);
    bool (*set_weather)(void* user, NoolithStr name, bool now);           /* false: no such weather */
    bool (*weather_name)(void* user, NoolithBuffer* out);
    void (*set_input_enabled)(void* user, bool enabled);                  /* the player's controls */
    void (*post_process_effector)(void* user, int32_t id, NoolithStr file, bool cyclic); /* file empty: removed */
    void (*set_paused)(void* user, bool paused);
    bool (*is_paused)(void* user);
    uint32_t (*start_sound)(void* user, const NoolithSound* sound);       /* the host's handle; 0: none */
    void (*update_sound)(void* user, uint32_t handle, const NoolithSound* sound);
    void (*stop_sound)(void* user, uint32_t handle, bool deferred);
    bool (*sound_playing)(void* user, uint32_t handle);
    uint32_t (*sound_length)(void* user, NoolithStr name);                /* ms; 0: not there */
    uint32_t (*start_particles)(void* user, NoolithStr name, const float position[3]); /* 0: none */
    void (*move_particles)(void* user, uint32_t handle, const float position[3]);
    void (*stop_particles)(void* user, uint32_t handle, bool deferred);
    void (*remove_particles)(void* user, uint32_t handle);
    bool (*particles_playing)(void* user, uint32_t handle);
    bool (*particles_looped)(void* user, NoolithStr name);                /* plays until stopped */
} NoolithScriptHost;

/* An engine over a converted game's data folder (UTF-8). host is copied and may be null. */
NoolithEngine* noolith_engine_new(NoolithStr data_dir, const NoolithScriptHost* host, uint32_t flags);
/* The scripts' objects are destroyed (the host is still called), then the state closes. */
void noolith_engine_free(NoolithEngine* engine);
/* Loads the scripts and runs the game's start; false if a script failed (logged). */
bool noolith_engine_start(NoolithEngine* engine);
bool noolith_engine_is_started(const NoolithEngine* engine);
/* The engine's clock and the frame's delta: whole milliseconds (rounded) added on. */
void noolith_engine_advance(const NoolithEngine* engine, float delta_seconds);
uint32_t noolith_engine_sounds_assumed(const NoolithEngine* engine);
void noolith_engine_set_level_name(const NoolithEngine* engine, NoolithStr level);
/* A new game from all.spawn; false (noolith_last_error) if it couldn't be made. */
bool noolith_engine_start_game(const NoolithEngine* engine);
bool noolith_engine_has_alife(const NoolithEngine* engine);
/* The player as a new game makes them, for the engine's inventory and HUD. */
bool noolith_engine_new_game_actor(const NoolithEngine* engine);
/* Lua run in the global namespace; what it returns as text through each. False: the error. */
bool noolith_engine_run_string(const NoolithEngine* engine, NoolithStr code, NoolithEachStr each, void* user);
void noolith_engine_execute_console(const NoolithEngine* engine, NoolithStr command);
/* The game's UI on (the HUD; the dialogs the scripts open go to it) or off. */
void noolith_engine_set_game_ui_active(const NoolithEngine* engine, bool active);

/* The level's objects, by their ids. */
typedef struct NoolithObjectSpawn
{
    uint16_t id;
    NoolithStr name;     /* "actor", "zat_stalker_123" */
    NoolithStr section;  /* its system.ltx section */
    int32_t clsid;       /* its script clsid; -1: from the section's class */
    float position[3];
    float direction[3];
} NoolithObjectSpawn;

/* Brings an object onto the level (its binder made, net_spawn run); false if refused. */
bool noolith_engine_spawn_object(const NoolithEngine* engine, const NoolithObjectSpawn* spawn);
/* Where it is now; its binder's update runs when due. False if it isn't on the level. */
bool noolith_engine_update_object(const NoolithEngine* engine, uint16_t id, uint32_t delta_ms, const float position[3], const float direction[3]);
bool noolith_engine_destroy_object(const NoolithEngine* engine, uint16_t id);
bool noolith_engine_has_object(const NoolithEngine* engine, uint16_t id);
bool noolith_engine_object_running(const NoolithEngine* engine, uint16_t id);

/* The simulation's frame. */
void noolith_engine_update_alife(const NoolithEngine* engine, uint32_t delta_ms);

/* A person or monster of the simulation coming onto the level or leaving it. */
typedef struct NoolithALifeSwitch
{
    uint16_t id;
    bool online;
    NoolithStr name;
    NoolithStr section;
    NoolithStr visual;   /* its model */
    float position[3];
    float heading;       /* radians: its torso's yaw */
    bool alive;
    bool stalker;        /* a person (a trader too), else a monster */
    uint16_t squad;
    int32_t squad_index; /* 0: the commander */
} NoolithALifeSwitch;
typedef void (*NoolithEachSwitch)(void* user, const NoolithALifeSwitch* change);
/* The switches since the last call, in order; how many. */
size_t noolith_engine_take_alife_switches(const NoolithEngine* engine, NoolithEachSwitch each, void* user);
/* An object of the simulation died (killer 65535: none). */
void noolith_engine_alife_died(const NoolithEngine* engine, uint16_t id, uint16_t killer);
/* One line on the simulation. */
NoolithStr noolith_engine_describe_alife(const NoolithEngine* engine);

/* What the post-process effectors make of the picture (SPPInfo). */
typedef struct NoolithPostProcess
{
    float blur;
    float gray;
    float duality_h;
    float duality_v;
    float noise_intensity;
    float noise_grain;
    float noise_fps;
    float color_base[3]; /* the picture x this x 2 */
    float color_gray[3]; /* the grey picture's weights */
    float color_add[3];
    NoolithStr color_map1;
    NoolithStr color_map2;
    float color_map_influence;
    float color_map_interpolate;
    bool identity;       /* nothing to apply */
} NoolithPostProcess;
/* The effectors moved on by a frame; out may be null. */
bool noolith_engine_update_post_effectors(const NoolithEngine* engine, float delta_seconds, NoolithPostProcess* out);
size_t noolith_engine_post_effectors_playing(const NoolithEngine* engine);

/* The actor's tasks (state 0 in progress, 1 failed, 2 completed, ...) and news, in order. */
typedef void (*NoolithEachTask)(void* user, NoolithStr id, int32_t state);
size_t noolith_engine_each_task(const NoolithEngine* engine, NoolithEachTask each, void* user);
typedef void (*NoolithEachNews)(void* user, NoolithStr caption, NoolithStr text);
size_t noolith_engine_each_news(const NoolithEngine* engine, NoolithEachNews each, void* user);
/* The engine functions the scripts asked for that aren't ported, in order. */
size_t noolith_engine_each_missing_api(const NoolithEngine* engine, NoolithEachStr each, void* user);

/* The scripts' sampling profiler. drop_profile_gap before the scripts' frame drops the ticks
   gathered while none ran. stop gives the samples, a summary and the folded stacks. */
void noolith_engine_start_profile(const NoolithEngine* engine, int32_t interval_ms);
bool noolith_engine_is_profiling(const NoolithEngine* engine);
void noolith_engine_drop_profile_gap(const NoolithEngine* engine);
int32_t noolith_engine_stop_profile(const NoolithEngine* engine, size_t top, NoolithStr* summary, NoolithStr* folded);

/* X-Ray's time of a date (generate_time), ms. */
uint64_t noolith_xray_generate_time(uint32_t year, uint32_t month, uint32_t day, uint32_t hour, uint32_t minute, uint32_t second, uint32_t ms);

#ifdef __cplusplus
}

/* For C++: a NoolithStr of a string literal or a std::string-like (data(), size()). */
inline NoolithStr noolith_str(const char* text)
{
    size_t size = 0;
    while (text && text[size])
    {
        ++size;
    }
    return NoolithStr{text, size};
}
template <typename T> inline NoolithStr noolith_str(const T& text) { return NoolithStr{text.data(), text.size()}; }
#endif

#endif
