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
 * - Positions are X-Ray's: left-handed, Y up, metres. What the core makes for Unreal itself
 *   is in Unreal space (cm), as the C++ made it: the details, the level's spawn and static
 *   particles, the transforms of noolith_xray_*_to_unreal.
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

/* ---- the converter: the games' installs, converting one, converted data ------------------- */

#define NOOLITH_GAME_SHADOW_OF_CHERNOBYL 0
#define NOOLITH_GAME_CLEAR_SKY 1
#define NOOLITH_GAME_CALL_OF_PRIPYAT 2
#define NOOLITH_GAME_ANOMALY 3
#define NOOLITH_EDITION_ORIGINAL 0
#define NOOLITH_EDITION_ENHANCED 1
#define NOOLITH_STORE_UNKNOWN 0
#define NOOLITH_STORE_GOG 1
#define NOOLITH_STORE_STEAM 2
#define NOOLITH_STORE_EPIC 3

/* The conversion's steps (manifest.json records each). */
#define NOOLITH_STEP_TEXTURES (1u << 0)
#define NOOLITH_STEP_MODELS (1u << 1)
#define NOOLITH_STEP_ANIMATIONS (1u << 2)
#define NOOLITH_STEP_LEVELS (1u << 3)
#define NOOLITH_STEP_TEXT (1u << 4)
#define NOOLITH_STEP_COPY (1u << 5)
#define NOOLITH_STEP_PHYSICS (1u << 6)
#define NOOLITH_STEP_ALL 0xFFFFFFFFu
#define NOOLITH_STEP_REQUIRED 0x7Fu

/* Converted data's state. */
#define NOOLITH_DATA_MISSING 0
#define NOOLITH_DATA_OUTDATED 1
#define NOOLITH_DATA_CURRENT 2

/* Pixel formats (of .ntex and of a texture for the graphics card). */
#define NOOLITH_PIXEL_UNKNOWN 0u
#define NOOLITH_PIXEL_BC1 1u
#define NOOLITH_PIXEL_BC2 2u
#define NOOLITH_PIXEL_BC3 3u
#define NOOLITH_PIXEL_BC4 4u
#define NOOLITH_PIXEL_BC5 5u
#define NOOLITH_PIXEL_BC7 6u
#define NOOLITH_PIXEL_BGRA8 7u
#define NOOLITH_PIXEL_RGBA8 8u
#define NOOLITH_PIXEL_G8 9u
#define NOOLITH_PIXEL_RGBA16F 10u

/* An install (lives for the call it is handed to). Its text and paths are UTF-8. */
typedef struct NoolithGameInstall
{
    NoolithStr root;            /* the folder */
    NoolithStr name;            /* its converted data's folder: "cop_original", "soc_ee", "anomaly" */
    int32_t game;               /* NOOLITH_GAME_* */
    int32_t edition;            /* NOOLITH_EDITION_* */
    int32_t store;              /* NOOLITH_STORE_* */
    NoolithStr game_name;       /* "Call of Pripyat" */
    NoolithStr edition_name;    /* "Enhanced Edition" */
    NoolithStr store_name;      /* "GOG" */
    NoolithStr patch;           /* "1.6.02" (Anomaly "1.5.3") when the files say, else empty */
    NoolithStr fsgame;          /* its fsgame.ltx */
} NoolithGameInstall;
typedef void (*NoolithEachInstall)(void* user, const NoolithGameInstall* install);
/* The installs GOG, Steam and Epic know of; how many. */
size_t noolith_find_installs(NoolithEachInstall each, void* user);
/* The game in a folder; false if it isn't one Noolith knows. */
bool noolith_identify_install(NoolithStr folder, NoolithEachInstall each, void* user);
/* The install converted data was made from, if it is still there. */
bool noolith_converted_from(NoolithStr data_dir, NoolithEachInstall each, void* user);

typedef struct NoolithDataStatus
{
    int32_t state;              /* NOOLITH_DATA_* */
    uint32_t outdated_steps;    /* the required steps to convert again */
    NoolithStr converter;       /* the version that made it, when complete (for the call) */
    bool source_changed;        /* a step came from the install as it was before a change */
} NoolithDataStatus;
typedef void (*NoolithEachDataStatus)(void* user, const NoolithDataStatus* status);
/* Converted data's state (manifest.json): current only when every required step ran
   completely at a version this build accepts and, with check_source, from the install as it
   is now. */
void noolith_data_status(NoolithStr data_dir, bool check_source, NoolithEachDataStatus each, void* user);
/* A step's name for its bit (empty: none); lives for ever. */
NoolithStr noolith_step_name(uint32_t step);
/* A step's bit for its name; 0: none. */
uint32_t noolith_step_from_name(NoolithStr name);
/* The converter's version ("0.4.3"); lives for ever. */
NoolithStr noolith_converter_version(void);
/* physics.json's version this build writes (older needs converting again). */
int32_t noolith_physics_version(void);

/* A texture for the graphics card to enhance: its decoded top mip and what to make of it. */
typedef struct NoolithGpuTextureJob
{
    uint32_t width, height;
    const uint8_t* rgba;        /* width x height RGBA8 as stored (sRGB stays sRGB) */
    uint32_t scale;             /* integer upscale */
    bool colour;                /* sharpen and contrast apply */
    float sharpen, contrast;
    uint32_t format;            /* NOOLITH_PIXEL_BC1, _BC3, _BC4 or _BC5 */
    uint32_t mip_count;         /* mips to make, from the upscaled top down */
} NoolithGpuTextureJob;
typedef struct NoolithNtexMip
{
    uint32_t width, height, depth, reserved;
    uint64_t data_size;         /* bytes, all faces and slices */
} NoolithNtexMip;
typedef struct NoolithGpuTextureResult NoolithGpuTextureResult;
/* The finished mip chain (copied): the top mip's size, the mips and their blocks, mip-major as
   in .ntex. */
void noolith_gpu_texture_result_set(NoolithGpuTextureResult* result, uint32_t width, uint32_t height, const NoolithNtexMip* mips, size_t mip_count, NoolithStr data);
/* The front end's side of a conversion, called from the converter's threads (progress one at
   a time, gpu_texture from several at once); a null entry means none. */
typedef struct NoolithConversionHost
{
    void* user;
    void (*progress)(void* user, NoolithStr step, size_t done, size_t total);
    /* true with the result set; false for the CPU to do it */
    bool (*gpu_texture)(void* user, const NoolithGpuTextureJob* job, NoolithGpuTextureResult* result);
} NoolithConversionHost;
typedef struct NoolithConversionOptions
{
    uint32_t steps;             /* NOOLITH_STEP_* */
    NoolithStr pattern;         /* models, animations, text and copying limited to these game paths */
    const NoolithStr* levels;   /* only these levels (none: every one) */
    size_t level_count;
    bool write_glb;             /* .glb copies of models and level cells too */
    bool enhance_textures;      /* upscaled twice, a subtle sharpen and contrast */
    uint32_t threads;           /* 0: as many as the machine has */
} NoolithConversionOptions;
/* Every step, file and level, textures enhanced, no .glb. */
void noolith_conversion_options_init(NoolithConversionOptions* options);
/* A conversion's report; its text is UTF-8. */
typedef struct NoolithConversionReport NoolithConversionReport;
typedef struct NoolithStepReport
{
    NoolithStr name;            /* "textures", "models", ... */
    size_t converted, failed;
    uint64_t bytes_out;
    const NoolithStr* errors;
    size_t error_count;
} NoolithStepReport;
typedef void (*NoolithEachStepReport)(void* user, const NoolithStepReport* step);
/* Converts the game in a folder into out_dir (options null: the defaults). What can't be
   converted is counted in its step's report; null (and why) when the whole run stops. */
NoolithConversionReport* noolith_convert(NoolithStr install_root, NoolithStr out_dir, const NoolithConversionOptions* options, const NoolithConversionHost* host);
void noolith_conversion_report_free(NoolithConversionReport* report);
double noolith_conversion_report_seconds(const NoolithConversionReport* report);
/* The steps that ran, by name (each and its text for the call); how many items failed. */
size_t noolith_conversion_report_each_step(const NoolithConversionReport* report, NoolithEachStepReport each, void* user);
/* What the install's files couldn't give, and archived files with a wrong CRC (read anyway, as
   the game does); how many. */
size_t noolith_conversion_report_each_warning(const NoolithConversionReport* report, NoolithEachStr each, void* user);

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
/* The game's scripts by name (lower case, sorted). */
void noolith_engine_each_script_name(const NoolithEngine* engine, NoolithEachStr each, void* user);
/* A script compiled in its namespace without running it; false (and the error) if it doesn't
   compile. */
bool noolith_engine_compile_script(const NoolithEngine* engine, NoolithStr name);
/* A script's top level run in its namespace, even if it ran already; false (and the error) if
   it failed. */
bool noolith_engine_run_script(const NoolithEngine* engine, NoolithStr name);
/* A function called by its full name ("xr_logic.foo") without arguments; false (and the
   error) if there is none or it failed. */
bool noolith_engine_call_function(const NoolithEngine* engine, NoolithStr name);
/* One of the UI's tutorials ("intro_game": a new game opens with it); false if there is none. */
bool noolith_engine_start_tutorial(const NoolithEngine* engine, NoolithStr name);
void noolith_engine_execute_console(const NoolithEngine* engine, NoolithStr command);
/* The game's UI on (the HUD; the dialogs the scripts open go to it) or off. */
void noolith_engine_set_game_ui_active(const NoolithEngine* engine, bool active);
bool noolith_engine_game_ui_active(const NoolithEngine* engine);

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

/* Where an online person or monster is this frame, walking the level. */
typedef struct NoolithCreaturePose
{
    uint16_t id;
    float position[3];
    float heading;      /* X-Ray's yaw (radians) */
    uint8_t movement;   /* 0 standing, 1 walking, 2 running */
} NoolithCreaturePose;
typedef void (*NoolithEachPose)(void* user, const NoolithCreaturePose* pose);
/* The online people and monsters where they are this frame, by id; how many. None before a
   game has started. */
size_t noolith_engine_each_creature_pose(const NoolithEngine* engine, NoolithEachPose each, void* user);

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

/* ---- the player's game ------------------------------------------------------------------ */

/* The player of the game being played: the actor, the item catalogue, the hands, the items
   lying in the levels, the ballistics. It outlives each level's engine; the functions that
   work with the level take its engine, which may be null (between levels). Speeds are m/s,
   angles radians. */
typedef struct NoolithGame NoolithGame;

NoolithGame* noolith_game_open(NoolithStr data_dir);
void noolith_game_free(NoolithGame* game);
bool noolith_game_has_actor(const NoolithGame* game);
/* The actor of a new game (the levels' items cleared). */
bool noolith_game_new_actor(const NoolithGame* game, const NoolithEngine* engine);
/* The actor handed to a level's engine (made for a new game if there's none). */
bool noolith_game_attach(const NoolithGame* game, const NoolithEngine* engine);
/* A saved actor (JSON) over a new game's; false if it didn't read. */
bool noolith_game_set_actor_json(const NoolithGame* game, const NoolithEngine* engine, NoolithStr json);
NoolithStr noolith_game_actor_json(const NoolithGame* game);

typedef struct NoolithActorMotion
{
    bool moving;
    bool running;
    bool sprinting;
    bool jumped;  /* a jump started this frame */
} NoolithActorMotion;
/* The actor's frame: where the player is, their heading (atan2(x, z) of the forward
   direction), how they move. */
bool noolith_game_update_actor(const NoolithGame* game, const NoolithEngine* engine, float delta_seconds, const float position[3], float heading, const NoolithActorMotion* motion);

typedef struct NoolithShooter
{
    float velocity;          /* m/s */
    float angular_velocity;  /* rad/s */
    bool crouch;
    bool accelerated;
} NoolithShooter;

enum
{
    NOOLITH_HIT_BURN = 0,
    NOOLITH_HIT_SHOCK,
    NOOLITH_HIT_CHEMICAL_BURN,
    NOOLITH_HIT_RADIATION,
    NOOLITH_HIT_TELEPATIC,
    NOOLITH_HIT_WOUND,
    NOOLITH_HIT_FIRE_WOUND,
    NOOLITH_HIT_STRIKE,
    NOOLITH_HIT_EXPLOSION,
    NOOLITH_HIT_WOUND_2,
    NOOLITH_HIT_LIGHT_BURN,
    NOOLITH_HIT_PHYSIC_STRIKE
};

typedef struct NoolithWeaponSound
{
    NoolithStr file;
    float volume;
    float delay;
} NoolithWeaponSound;

/* A bullet fired, for the front end's ballistics. */
typedef struct NoolithShot
{
    float origin[3];
    float direction[3];
    float speed;
    float power;
    float impulse;
    float max_distance;
    float armor_piercing;
    float pierce;          /* Shadow of Chernobyl's k_pierce */
    float air_resistance;
    int32_t kind;          /* NOOLITH_HIT_* */
    bool tracer;
    bool ricochet;
    bool explosive;
    bool magnetic_beam;
    bool aim_bullet;
    float wallmark_size;
    int32_t tracer_color;
    int32_t shot_number;
    uint32_t who;
    uint32_t weapon;
} NoolithShot;

/* What the weapon did this frame. The arrays and text live in the game until its next
   update_weapon. */
typedef struct NoolithWeaponFrame
{
    const NoolithWeaponSound* sounds;
    size_t sound_count;
    const NoolithShot* shots;
    size_t shot_count;
    bool shot;                 /* fired (not a knife's blow): the flash, smoke and shell below */
    NoolithStr flame_particles;
    NoolithStr smoke_particles;
    NoolithStr shell_particles;
    bool light;
    float light_color[3];
    float light_range;
    float light_time;
    float recoil_pitch;        /* the view turned by the recoil this frame, radians */
    float recoil_yaw;
    bool zoomed;
    float zoom_fov;            /* degrees when zoomed; 0: none */
    bool scope_shown;          /* the scope covers the screen: don't draw the hands */
} NoolithWeaponFrame;
/* The weapon's frame. view_fov: the view's field of view in degrees (0: unknown). out may be
   null. */
bool noolith_game_update_weapon(const NoolithGame* game, const NoolithEngine* engine, float delta_seconds, const float eye[3], const float direction[3], const NoolithShooter* shooter, float view_fov, NoolithWeaponFrame* out);
/* The fire key let go. */
void noolith_game_release_weapon(const NoolithGame* game, const NoolithEngine* engine);

typedef struct NoolithActorStatus
{
    float health;
    float power;
    float radiation;
    float weight;
    float max_weight;
    bool cant_walk;
    bool cant_sprint;
    bool dead;
} NoolithActorStatus;
bool noolith_game_actor_status(const NoolithGame* game, NoolithActorStatus* out);

/* A hit on the player. */
typedef struct NoolithHit
{
    int32_t kind;          /* NOOLITH_HIT_* */
    float power;
    float impulse;
    float armor_piercing;  /* the bullet's k_ap */
    NoolithStr bone;       /* lower case; empty: the whole body */
    float direction[3];
    uint32_t who;          /* 0xFFFF: none */
    uint32_t weapon;
    bool aim_bullet;
    bool add_wound;
} NoolithHit;
/* The player hit; their condition after it into out (may be null). */
bool noolith_game_hit_actor(const NoolithGame* game, const NoolithEngine* engine, const NoolithHit* hit, NoolithActorStatus* out);
/* How likely a shot at the player is to hit (1 with no actor). */
float noolith_game_hit_probability(const NoolithGame* game);
/* 0 novice, 1 stalker, 2 veteran, 3 master. */
void noolith_game_set_difficulty(const NoolithGame* game, int32_t difficulty);

/* The world's ballistics ([bullet_manager]). */
typedef struct NoolithBallistics
{
    float gravity;
    float air_resistance_k;
    float min_bullet_speed;
    float collision_energy_min;
    float collision_energy_max;
    float hit_probability_max_dist;
    float tracer_width;
    float tracer_length_max;
    float tracer_length_min;
    float time_factor;          /* bullet_velocity_time_factor */
    bool shadow_of_chernobyl;   /* its rule for the materials' shoot factors */
} NoolithBallistics;
bool noolith_game_ballistics(const NoolithGame* game, NoolithBallistics* out);
/* The game's system.ltx with the item configs: a handle of its own (a copy). */
NoolithIni* noolith_game_system_ini(const NoolithGame* game);

/* The hands (the player's HUD) as the front end draws them: it plays motion when the serial
   changes and says how long it runs, and only then does the motion run down (a draw, a
   reload). Text lives in the game until its next call that gives text. */
enum
{
    NOOLITH_HANDS_HIDDEN = 0,
    NOOLITH_HANDS_SHOWING,
    NOOLITH_HANDS_IDLE,
    NOOLITH_HANDS_RELOADING,
    NOOLITH_HANDS_SHOOTING,
    NOOLITH_HANDS_HIDING
};
/* X-Ray metres (x right, y up, z forward); heading, pitch, bank in degrees. */
typedef struct NoolithHudMeasures
{
    float hands_position[3];
    float hands_orientation[3];
    float item_position[3];
    float item_orientation[3];
} NoolithHudMeasures;
typedef struct NoolithHands
{
    bool visible;              /* something in the hands */
    int32_t state;             /* NOOLITH_HANDS_* */
    NoolithStr motion;         /* its name in the models */
    int32_t motion_serial;     /* changes with each new motion */
    bool motion_loops;
    NoolithStr hands_visual;   /* [actor_hud]'s model */
    bool has_item;
    NoolithStr section;        /* the item's hud section */
    NoolithStr visual;         /* its model */
    bool monolithic;           /* Shadow of Chernobyl's models with the hands inside */
    NoolithStr anchor;         /* the hands' bone it hangs on; empty: none */
    NoolithStr fire_bone;
    float fire_point[3];
    NoolithStr shell_bone;
    float shell_point[3];
    NoolithHudMeasures measures[2]; /* 4:3, then 16:9 */
} NoolithHands;
bool noolith_game_hands(const NoolithGame* game, NoolithHands* out);
/* The motion started: how long it runs (seconds; 0: the model has none, over at once). */
void noolith_game_hands_motion_length(const NoolithGame* game, float seconds);

/* The game's UI on (the actor handed to it) or off (its dialogs closed). */
bool noolith_game_set_ui_active(const NoolithGame* game, const NoolithEngine* engine, bool active);
/* A game key while a level is played (inventory, PDA, the weapon's); true if taken. */
bool noolith_game_key(const NoolithGame* game, const NoolithEngine* engine, int32_t dik, bool down);

/* The items lying in the levels (their ids). */
typedef void (*NoolithEachId)(void* user, uint32_t id);
/* Thrown out of the inventory since the last call, for the front end to place; how many. */
size_t noolith_game_take_dropped(const NoolithGame* game, NoolithEachId each, void* user);
void noolith_game_set_world_level(const NoolithGame* game, NoolithStr level);
/* The item the player could pick up now (0: none), among those visible says can be seen
   (null: all); the HUD's icon follows it. */
typedef bool (*NoolithVisible)(void* user, uint32_t id);
uint32_t noolith_game_update_pickup(const NoolithGame* game, const NoolithEngine* engine, const float feet[3], const float eye[3], const float direction[3], NoolithVisible visible, void* user);
bool noolith_game_pick_up(const NoolithGame* game, const NoolithEngine* engine, uint32_t id);
NoolithStr noolith_game_world_json(const NoolithGame* game);
/* From a save (empty: none); false if it didn't read. */
bool noolith_game_set_world_json(const NoolithGame* game, NoolithStr json);
/* An item lying in the level. Its text lives for the call it is handed to. */
typedef struct NoolithWorldItem
{
    uint32_t id;
    NoolithStr section;
    float position[3];
    float condition;
    int32_t ammo;        /* rounds, a magazine; -1: as the section has it */
    int32_t ammo_type;
    int32_t portions;    /* food and medicine; -1: as the section has it */
    NoolithStr spawn_key; /* "zaton:1234" for the level's own; empty for one thrown out */
} NoolithWorldItem;
typedef void (*NoolithEachWorldItem)(void* user, const NoolithWorldItem* item);
/* The items lying in the world's level now; how many. */
size_t noolith_game_world_items(const NoolithGame* game, NoolithEachWorldItem each, void* user);
bool noolith_game_world_item(const NoolithGame* game, uint32_t id, NoolithEachWorldItem each, void* user);
/* One of the level's own items: its id, or 0 if it was taken before. */
uint32_t noolith_game_world_add_spawned(const NoolithGame* game, NoolithStr section, NoolithStr spawn_key, const float position[3]);
/* A new item put into the level: its id. */
uint32_t noolith_game_world_add_new(const NoolithGame* game, NoolithStr section, const float position[3]);
bool noolith_game_world_take(const NoolithGame* game, uint32_t id);
/* Where it lies now. */
void noolith_game_world_move(const NoolithGame* game, uint32_t id, const float position[3]);
/* The use key pressed in the game's UI since it was last taken. */
bool noolith_game_peek_use_request(const NoolithGame* game);
bool noolith_game_take_use_request(const NoolithGame* game);
/* The HUD's tip for what the player looks at (65535: nothing), else the pick-up's. */
void noolith_game_show_use_tip(const NoolithGame* game, const NoolithEngine* engine, uint16_t looked_at);

/* The names a hands motion may have in a model, as X-Ray looks them up: the name, then its
   numbered variants name0 .. name7, of which X-Ray plays one the model has at random (else the
   name). Needs no game. */
void noolith_hud_each_motion_variant(NoolithStr motion, NoolithEachStr each, void* user);

/* ---- the level's talks, the main menu, the UI ------------------------------------------ */

/* The hands may show the weapon (the scripts haven't hidden or blocked it); true with none. */
bool noolith_engine_weapon_shown(const NoolithEngine* engine);
bool noolith_engine_game_dialog_open(const NoolithEngine* engine);
/* The inventory and the PDA closed. */
void noolith_engine_close_game_dialogs(const NoolithEngine* engine);
/* A talk or a search, as the use key starts them; false if there's none. */
bool noolith_engine_start_talk(const NoolithEngine* engine, uint16_t id);
bool noolith_engine_is_talking(const NoolithEngine* engine);
bool noolith_engine_start_search(const NoolithEngine* engine, uint16_t id);
bool noolith_engine_show_main_menu(const NoolithEngine* engine, bool show);
bool noolith_engine_is_main_menu_active(const NoolithEngine* engine);
/* The UI's frame at the UI's clock. */
void noolith_engine_ui_frame(const NoolithEngine* engine, uint32_t time_ms);
/* The UI's frame as it draws: textured rectangles back to front, in UI units (1024 x 768;
   the front end scales, keeping the shape). */
#define NOOLITH_UI_WIDTH 1024.0f
#define NOOLITH_UI_HEIGHT 768.0f
typedef struct NoolithRect
{
    float x1, y1; /* top left */
    float x2, y2; /* bottom right */
} NoolithRect;
typedef struct NoolithDrawQuad
{
    NoolithStr texture;   /* "ui\ui_common": under textures\, no extension; fonts are textures too */
    NoolithRect screen;   /* UI units */
    NoolithRect texels;   /* the texture's rectangle in texels (divide by the texture's size) */
    uint32_t color;       /* 0xAARRGGBB */
    bool additive;        /* hud\add-alpha */
    NoolithRect scissor;  /* UI units, when clipped */
    bool clipped;
    int32_t turn;         /* quarter turns clockwise of the texture in the rectangle */
    float angle;          /* radians clockwise, the rectangle turned about its centre */
} NoolithDrawQuad;
/* What the UI's last frame draws, and how many (count may be null): they live in the engine
   until its next draw_list. */
const NoolithDrawQuad* noolith_engine_draw_list(const NoolithEngine* engine, size_t* count);

/* The UI's input (the main menu when it's up, else the game's dialogs); true if taken. Keys are
   DirectInput's codes; a sequence playing sees a key first. Text is UTF-8. */
bool noolith_engine_ui_mouse_move(const NoolithEngine* engine, float x, float y);
bool noolith_engine_ui_mouse_button(const NoolithEngine* engine, int32_t button, bool down);
bool noolith_engine_ui_mouse_wheel(const NoolithEngine* engine, float delta);
bool noolith_engine_ui_key(const NoolithEngine* engine, int32_t dik, bool down);
bool noolith_engine_ui_key_hold(const NoolithEngine* engine, int32_t dik);
bool noolith_engine_ui_text_input(const NoolithEngine* engine, NoolithStr text);
bool noolith_engine_ui_needs_cursor(const NoolithEngine* engine);
/* The main menu's music; random: whether it plays in a random order (may be null). */
size_t noolith_engine_menu_music(const NoolithEngine* engine, NoolithEachStr each, void* user, bool* random);
/* X-Ray's game time now, ms. */
uint64_t noolith_engine_game_time(const NoolithEngine* engine);
/* A key's DirectInput code by its name ("kESCAPE"); 0 if none. */
int32_t noolith_key_from_name(NoolithStr name);

/* ---- the game materials, bullets, people and monsters ---------------------------------- */

/* The game's materials (gamemtl.xr), by index in the file's order. */
typedef struct NoolithMaterials NoolithMaterials;
#define NOOLITH_MATERIAL_BREAKABLE (1u << 0)
#define NOOLITH_MATERIAL_BOUNCEABLE (1u << 2)
#define NOOLITH_MATERIAL_BLOODMARK (1u << 4)
#define NOOLITH_MATERIAL_CLIMBABLE (1u << 5)
#define NOOLITH_MATERIAL_PASSABLE (1u << 7)
#define NOOLITH_MATERIAL_DYNAMIC (1u << 8)
#define NOOLITH_MATERIAL_LIQUID (1u << 9)
#define NOOLITH_MATERIAL_SUPPRESS_SHADOWS (1u << 10)
#define NOOLITH_MATERIAL_SUPPRESS_WALLMARKS (1u << 11)
#define NOOLITH_MATERIAL_ACTOR_OBSTACLE (1u << 12)
#define NOOLITH_MATERIAL_NO_RICOCHET (1u << 13)
#define NOOLITH_MATERIAL_INJURIOUS (1u << 28)
#define NOOLITH_MATERIAL_SHOOTABLE (1u << 29)
#define NOOLITH_MATERIAL_TRANSPARENT (1u << 30)
#define NOOLITH_MATERIAL_SLOW_DOWN (1u << 31)
typedef struct NoolithMaterial
{
    uint32_t id;
    NoolithStr name;            /* "materials\earth" */
    uint32_t flags;             /* NOOLITH_MATERIAL_* */
    float friction;
    float damping;
    float flotation;            /* 1: no slow-down walking through it */
    float sound_occlusion;
    float shoot_factor;         /* the armour piercing a bullet needs to go through */
    float bounce_damage_factor;
    float vis_transparency;
    float injurious_speed;      /* health lost a second standing in it */
    float density_factor;       /* speed a bullet loses a metre inside it */
} NoolithMaterial;
/* From gamemtl.xr's bytes, or the file on disk; null (noolith_last_error) if they don't read. */
NoolithMaterials* noolith_materials_load(NoolithStr bytes);
NoolithMaterials* noolith_materials_open(NoolithStr path);
void noolith_materials_free(NoolithMaterials* materials);
size_t noolith_materials_count(const NoolithMaterials* materials);
/* A material by index; its name lives in the handle until its next call giving text. */
bool noolith_materials_get(const NoolithMaterials* materials, size_t index, NoolithMaterial* out);
/* -1 if none. */
int32_t noolith_materials_index_of(const NoolithMaterials* materials, NoolithStr name);
int32_t noolith_materials_index_of_id(const NoolithMaterials* materials, uint32_t id);
/* The lists of the pair of two materials (by index): -1 if they have none, else how many. */
enum
{
    NOOLITH_PAIR_STEP_SOUNDS = 0,
    NOOLITH_PAIR_BREAKING_SOUNDS,
    NOOLITH_PAIR_COLLIDE_SOUNDS,
    NOOLITH_PAIR_COLLIDE_PARTICLES,
    NOOLITH_PAIR_COLLIDE_MARKS
};
int32_t noolith_materials_pair_list(const NoolithMaterials* materials, int32_t index0, int32_t index1, int32_t kind, NoolithEachStr each, void* user);
size_t noolith_materials_pair_count(const NoolithMaterials* materials);
/* The pair at an index: its two materials' ids. */
bool noolith_materials_pair_at(const NoolithMaterials* materials, size_t index, uint32_t* id0, uint32_t* id1);
/* 0 to n - 1 from the game's own generator: how X-Ray picks from a pair's list. */
int32_t noolith_random_int(int32_t n);
/* The generator seeded (tools and tests that compare runs). */
void noolith_seed_random(uint32_t seed);

/* A bullet in flight: the front end ray casts each stretch and says what it met. */
typedef struct NoolithBullet NoolithBullet;
typedef struct NoolithImpact
{
    float power;    /* the hit's power */
    float impulse;  /* pushed into the object */
    bool stopped;
    bool ricochet;  /* flew off in a new direction */
    bool pierced;   /* went through */
    bool passed;    /* the material doesn't stop bullets at all (bushes) */
} NoolithImpact;
NoolithBullet* noolith_bullet_new(const NoolithShot* shot, const NoolithBallistics* ballistics);
void noolith_bullet_free(NoolithBullet* bullet);
/* The stretch it covers this frame; false when it has stopped flying. */
bool noolith_bullet_advance(const NoolithBullet* bullet, float delta_seconds, float from[3], float to[3]);
bool noolith_bullet_done(const NoolithBullet* bullet);
/* Whether a bullet reaching the player hits them (distance in metres). */
bool noolith_bullet_hits_actor(const NoolithBullet* bullet, float actor_probability, float weapon_probability, float shooter_factor, float distance);
/* It meets a surface of a game material (index of materials; -1 or null: none). */
bool noolith_bullet_hit_surface(const NoolithBullet* bullet, const float point[3], const float normal[3], const NoolithMaterials* materials, int32_t material, NoolithImpact* out);
/* The hit an impact makes on a bone (empty: the whole body); the bone's text lives in the
   bullet until its next make_hit. */
bool noolith_bullet_make_hit(const NoolithBullet* bullet, const NoolithImpact* impact, NoolithStr bone, NoolithHit* out);

/* A person's or a monster's condition (health, wounds, immunities, the bones' armour), from
   its section of the game's system.ltx: null if there is no such section. */
typedef struct NoolithCreature NoolithCreature;
NoolithCreature* noolith_creature_new(const NoolithIni* system_ini, NoolithStr section);
void noolith_creature_free(NoolithCreature* creature);
/* "creatures\human" or "creatures\medium": its body's game material. */
NoolithStr noolith_creature_body_material(const NoolithCreature* creature);
/* A hit; true if it killed them. */
bool noolith_creature_hit(const NoolithCreature* creature, const NoolithHit* hit);
/* Game seconds gone by (wounds bleed, health comes back); true if that killed them. */
bool noolith_creature_update(const NoolithCreature* creature, float game_seconds);
bool noolith_creature_alive(const NoolithCreature* creature);
float noolith_creature_health(const NoolithCreature* creature);
/* 0xFFFF: no one. */
uint32_t noolith_creature_last_hitter(const NoolithCreature* creature);
void noolith_creature_set_dead(const NoolithCreature* creature);

/* ---- the game graph ---------------------------------------------------------------------- */

/* game.graph: the Zone's levels and the A-Life's way points across them (X-Ray space). */
typedef struct NoolithGameGraph NoolithGameGraph;
typedef struct NoolithGameLevel
{
    uint8_t id;
    NoolithStr name;        /* "zaton" */
    NoolithStr section;     /* its section of game_levels.ltx */
    float offset[3];        /* where the level lies on the Zone */
} NoolithGameLevel;
typedef struct NoolithGameVertex
{
    float level_point[3];   /* on its level */
    float game_point[3];    /* on the Zone */
    uint8_t level_id;
    uint32_t level_vertex_id;
    uint8_t vertex_types[4];
    uint8_t edge_count;
    uint8_t death_point_count;
} NoolithGameVertex;
typedef void (*NoolithEachGameLevel)(void* user, const NoolithGameLevel* level);
/* Null (and why) on bad data. */
NoolithGameGraph* noolith_game_graph_read(NoolithStr bytes);
void noolith_game_graph_free(NoolithGameGraph* graph);
uint32_t noolith_game_graph_version(const NoolithGameGraph* graph);
/* The levels by id; each and its text live for the call. */
void noolith_game_graph_each_level(const NoolithGameGraph* graph, NoolithEachGameLevel each, void* user);
uint32_t noolith_game_graph_vertex_count(const NoolithGameGraph* graph);
/* False: no such vertex. */
bool noolith_game_graph_vertex(const NoolithGameGraph* graph, uint32_t index, NoolithGameVertex* out);

/* ---- the level's spawn and static particles ----------------------------------------------- */

/* A level's level.spawn: the objects it starts with. Like the converted data, positions and
   transforms here are in Unreal space (cm). A transform is 12 floats: rows X, Y, Z axes,
   translation. */
typedef struct NoolithLevelSpawn NoolithLevelSpawn;
typedef struct NoolithSpawnObject
{
    NoolithStr section;     /* "physic_object", "actor", "medkit", ... */
    NoolithStr name;        /* "zat_physic_object_0015" */
    float position[3];      /* Unreal space, cm */
    float angles[3];        /* X-Ray's o_Angle (radians: pitch, yaw, roll) */
    float transform[12];    /* Unreal space */
    uint16_t version;       /* the spawn packet's */
    uint16_t id;
    uint16_t parent;        /* 0xFFFF: none; else inside that one's inventory */
    size_t string_count;    /* the strings of its packet (noolith_level_spawn_each_string) */
    NoolithStr state;       /* the entity's own data, for its class to read */
} NoolithSpawnObject;
/* Packets that don't decode are left out, so it always gives a handle. */
NoolithLevelSpawn* noolith_level_spawn_read(NoolithStr bytes);
void noolith_level_spawn_free(NoolithLevelSpawn* spawn);
size_t noolith_level_spawn_count(const NoolithLevelSpawn* spawn);
/* Its text and state live in the handle until its next call that gives text. False: no such
   index. */
bool noolith_level_spawn_get(const NoolithLevelSpawn* spawn, size_t index, NoolithSpawnObject* out);
/* The strings of an object's packet in order (its name, then the printable zero-terminated
   ones of three characters or more): its model is one of them. */
void noolith_level_spawn_each_string(const NoolithLevelSpawn* spawn, size_t index, NoolithEachStr each, void* user);

/* A level's level.ps_static: particle effects placed in it. */
typedef struct NoolithStaticParticles NoolithStaticParticles;
/* What doesn't decode is left out, so it always gives a handle. */
NoolithStaticParticles* noolith_static_particles_read(NoolithStr bytes);
void noolith_static_particles_free(NoolithStaticParticles* particles);
size_t noolith_static_particles_count(const NoolithStaticParticles* particles);
/* The effect ("zones\zone_thermal_idle", living in the handle until its next call that gives
   text) and its transform (Unreal space); false: no such index. */
bool noolith_static_particles_get(const NoolithStaticParticles* particles, size_t index, NoolithStr* effect, float transform[12]);

/* X-Ray's angles (Fmatrix::setXYZ) placed at an X-Ray position, as an Unreal transform. */
void noolith_xray_angles_to_unreal(const float angles[3], const float position[3], float out[12]);
/* An X-Ray matrix (row-major 4 x 4: rows i, j, k, c; metres) as an Unreal transform. */
void noolith_xray_matrix_to_unreal(const float matrix[16], float out[12]);

/* ---- light animations ------------------------------------------------------------------ */

/* lanims.xr: named colour key frames that lamps, campfires and anomalies cycle through. */
typedef struct NoolithLightAnimations NoolithLightAnimations;
typedef struct NoolithLightAnimation
{
    NoolithStr name;    /* lower case */
    float fps;
    int32_t frame_count;
    size_t key_count;
} NoolithLightAnimation;
/* A key: its frame and colour, 0xAARRGGBB. */
typedef void (*NoolithEachLightKey)(void* user, int32_t frame, uint32_t color);
/* Null (and why) if it doesn't decode. */
NoolithLightAnimations* noolith_light_animations_load(NoolithStr bytes);
void noolith_light_animations_free(NoolithLightAnimations* animations);
size_t noolith_light_animations_count(const NoolithLightAnimations* animations);
/* By name, any case; -1 if there is none. */
int32_t noolith_light_animations_index_of(const NoolithLightAnimations* animations, NoolithStr name);
/* Its name lives in the handle until its next call that gives text. False: no such index. */
bool noolith_light_animations_get(const NoolithLightAnimations* animations, size_t index, NoolithLightAnimation* out);
/* Its keys in frame order. */
void noolith_light_animations_each_key(const NoolithLightAnimations* animations, size_t index, NoolithEachLightKey each, void* user);
/* The colour at time t (s), looping: 0xAARRGGBB; white if there is no such index. */
uint32_t noolith_light_animations_calculate(const NoolithLightAnimations* animations, size_t index, float t);
/* The same as 0..1 red, green, blue, alpha; false (and white) if there is no such index. */
bool noolith_light_animations_color(const NoolithLightAnimations* animations, size_t index, float t, float rgba[4]);

/* ---- particle effects on the CPU ---------------------------------------------------------- */

/* An effect's flags (CPEDef). */
#define NOOLITH_PARTICLE_SPRITE (1u << 0)
#define NOOLITH_PARTICLE_FRAMED (1u << 10)
#define NOOLITH_PARTICLE_ANIMATED (1u << 11)
#define NOOLITH_PARTICLE_RANDOM_FRAME (1u << 12)
#define NOOLITH_PARTICLE_RANDOM_PLAYBACK (1u << 13)
#define NOOLITH_PARTICLE_TIME_LIMIT (1u << 14)
#define NOOLITH_PARTICLE_ALIGN_TO_PATH (1u << 15)
#define NOOLITH_PARTICLE_COLLISION (1u << 16)
#define NOOLITH_PARTICLE_COLLISION_DEL (1u << 17)
#define NOOLITH_PARTICLE_VELOCITY_SCALE (1u << 18)
#define NOOLITH_PARTICLE_COLLISION_DYN (1u << 19)
#define NOOLITH_PARTICLE_WORLD_ALIGN (1u << 20)
#define NOOLITH_PARTICLE_FACE_ALIGN (1u << 21)
#define NOOLITH_PARTICLE_CULLING (1u << 22)
#define NOOLITH_PARTICLE_CULL_CCW (1u << 23)

/* A game's particles.xr: effects and groups of them. X-Ray space. */
typedef struct NoolithParticleLibrary NoolithParticleLibrary;
typedef struct NoolithParticleEffectDef
{
    NoolithStr name;        /* "zones\zone_thermal_idle" */
    NoolithStr shader;      /* "particles\add", "particles\blend", ... */
    NoolithStr texture;     /* "pfx\pfx_smoke_01" */
    uint32_t flags;         /* NOOLITH_PARTICLE_* */
    uint32_t max_particles;
    float time_limit;       /* s, with NOOLITH_PARTICLE_TIME_LIMIT */
} NoolithParticleEffectDef;
/* Effects whose action lists don't decode are left out, so it always gives a handle. */
NoolithParticleLibrary* noolith_particles_load(NoolithStr bytes);
void noolith_particles_free(NoolithParticleLibrary* library);
size_t noolith_particles_effect_count(const NoolithParticleLibrary* library);
size_t noolith_particles_group_count(const NoolithParticleLibrary* library);
/* By name (any case, \ or /); -1 if there is none. */
int32_t noolith_particles_find_effect(const NoolithParticleLibrary* library, NoolithStr name);
/* An effect or a group of that name. */
bool noolith_particles_exists(const NoolithParticleLibrary* library, NoolithStr name);
/* Its text lives in the library until its next call that gives text. False: no such index. */
bool noolith_particles_effect(const NoolithParticleLibrary* library, size_t index, NoolithParticleEffectDef* out);
/* A group's name and time limit (s, 0: none); the name lives in the library until its next
   call that gives text. False: no such index. */
bool noolith_particles_group(const NoolithParticleLibrary* library, size_t index, NoolithStr* name, float* time_limit);
/* CParticleEffect::IsLooped: an effect, or a group, with no time limit. */
bool noolith_particles_looped(const NoolithParticleLibrary* library, NoolithStr name);
/* An effect, or any of a group's (its items and their children), collides with the level: it
   wants a region. */
bool noolith_particles_collides(const NoolithParticleLibrary* library, NoolithStr name);

/* An effect or a group playing. */
typedef struct NoolithParticlePlayer NoolithParticlePlayer;
/* A particle as CParticleEffect::ParticleRenderStream draws it: corners at position +/- the
   two half axes. mode 0 faces the camera (t: its up, r: its right), 1 goes along its path (t:
   its direction, r: normalize(t x the camera's direction)), 2 has fixed axes t and r. The half
   axes: (t sina + r cosa) rx and (t cosa - r sina) ry. */
typedef struct NoolithParticleSprite
{
    int32_t mode;
    float position[3], direction[3], t[3], r[3];
    float rx, ry, sina, cosa;
    float uv[4];        /* left top u, v, right bottom u, v */
    float color[4];     /* 0..1 as the game has it (gamma) */
} NoolithParticleSprite;
/* A sprite of the effect of that index in the library. */
typedef void (*NoolithEachParticleSprite)(void* user, size_t effect, const NoolithParticleSprite* sprite);
/* The level's static triangles around an effect that collides: X-Ray metres, nine floats a
   triangle (the level's winding), on a grid from (min_x, min_z) of dim_x by dim_z cells. */
typedef struct NoolithParticleRegion
{
    float min_x, min_z, cell_size;
    uint32_t dim_x, dim_z;
    const float* triangles;
    size_t triangle_count;
} NoolithParticleRegion;
/* The effect or group of that name (a group first), its random sequences from the seed; null
   (and why) if there is neither. */
NoolithParticlePlayer* noolith_particle_player_new(const NoolithParticleLibrary* library, NoolithStr name, uint32_t seed);
void noolith_particle_player_free(NoolithParticlePlayer* player);
/* Where it is: an X-Ray matrix (rows i, j, k, c; metres) and its velocity (m/s, or null). */
bool noolith_particle_player_update_parent(const NoolithParticlePlayer* player, const float matrix[16], const float velocity[3]);
/* Starts it and runs its first 33 ms at once (CParticlesObject::Play). */
void noolith_particle_player_play(const NoolithParticlePlayer* player);
/* At once, or deferred (what is flying flies on). */
void noolith_particle_player_stop(const NoolithParticlePlayer* player, bool deferred);
/* A frame of whole milliseconds. */
void noolith_particle_player_on_frame(const NoolithParticlePlayer* player, uint32_t ms);
bool noolith_particle_player_is_playing(const NoolithParticlePlayer* player);
/* The level around it, for its effects that collide (copied); null takes it away. */
bool noolith_particle_player_set_region(const NoolithParticlePlayer* player, const NoolithParticleRegion* region);
/* Every particle of every effect playing, as a sprite; how many. */
size_t noolith_particle_player_each_sprite(const NoolithParticlePlayer* player, NoolithEachParticleSprite each, void* user);

/* ---- particle effects on the graphics card ------------------------------------------------ */

/* The records the shaders (Shaders/NoolithParticles.usf) work on: their sizes and the commands
   (the shader repeats them). */
#define NOOLITH_GPU_EMITTER_DWORDS 32u
#define NOOLITH_GPU_PLAYER_DWORDS 16u
#define NOOLITH_GPU_ITEM_DWORDS 16u
#define NOOLITH_GPU_POOL_DWORDS 8u
#define NOOLITH_GPU_DEF_DWORDS 32u
#define NOOLITH_GPU_ACTION_VECS 31u
#define NOOLITH_GPU_PARTICLE_VECS 5u
#define NOOLITH_GPU_RENDER_TEXELS 6u
#define NOOLITH_GPU_RENDER_WIDTH 4096u
#define NOOLITH_GPU_NONE 0xFFFFFFFFu
#define NOOLITH_GPU_CMD_UPDATE_PARENT 1u
#define NOOLITH_GPU_CMD_STOP 2u
#define NOOLITH_GPU_CMD_STOP_DEFERRED 4u
#define NOOLITH_GPU_CMD_PLAY 8u
#define NOOLITH_GPU_CMD_ON_FRAME 16u
/* The buffers a write goes to. */
#define NOOLITH_GPU_W_EMITTERS 0u
#define NOOLITH_GPU_W_ACTION_STATES 1u
#define NOOLITH_GPU_W_PLAYERS 2u
#define NOOLITH_GPU_W_ITEMS 3u
#define NOOLITH_GPU_W_POOLS 4u

/* A level's particle players on the graphics card: what goes into the buffers each frame
   (FNoolithGpuParticles's bookkeeping). The front end keeps the buffers and runs the shaders. */
typedef struct NoolithGpuParticles NoolithGpuParticles;
/* A run of particle slots drawn with one effect's sprites. */
typedef struct NoolithGpuParticleBatch
{
    uint32_t def;           /* the effect's index in the library */
    uint32_t slot_first, slots;
    uint32_t item;          /* its group item (0 for an effect) */
    uint32_t kind;          /* 0 the item's effect, 1 on-play children, 2 on-birth, 3 on-death */
} NoolithGpuParticleBatch;
typedef struct NoolithGpuParticlePlayer
{
    uint32_t player;
    uint32_t emitter_first, emitter_count;
    uint32_t main_emitters; /* the first ones: the items' (or the effect's) */
    uint32_t slot_first, slot_count;
    bool collides;          /* it wants a region */
    const NoolithGpuParticleBatch* batches;     /* live until the next player made */
    size_t batch_count;
} NoolithGpuParticlePlayer;
/* What to run this frame; the lists live in the handle until its next flush. */
typedef struct NoolithGpuParticleFrame
{
    uint64_t frame;
    bool force_render;
    bool has_tables;        /* the library's, when it changed: */
    const uint32_t* defs; size_t def_count;
    const uint32_t* actions; size_t action_count;      /* four dwords each */
    const int32_t* noise_perm; size_t noise_perm_count;
    const float* noise_grad; size_t noise_grad_count;  /* four floats each */
    bool has_regions;       /* the collision regions, when they changed: */
    const uint32_t* regions; size_t region_count;
    const uint32_t* cells; size_t cell_count;          /* two dwords each: first, count */
    const uint32_t* cell_tris; size_t cell_tri_count;
    const float* tris; size_t tri_count;               /* four floats each, three a triangle */
    const uint32_t* players; size_t player_count;      /* the players to run */
    const uint32_t* effects; size_t effect_count;      /* their main emitters */
    const uint32_t* children; size_t child_count;      /* and their children's */
    const uint32_t* commands; size_t command_count;    /* four dwords each, six a player */
    const uint32_t* writes; size_t write_count;        /* buffer, dword, value, 0: one a dword */
    uint32_t emitters, action_states, slots, player_records, items, pools;  /* the buffers' sizes */
} NoolithGpuParticleFrame;
NoolithGpuParticles* noolith_gpu_particles_new(void);
void noolith_gpu_particles_free(NoolithGpuParticles* gpu);
/* The library its players play (kept); its tables go with the next flush when it changed. */
void noolith_gpu_particles_set_library(const NoolithGpuParticles* gpu, const NoolithParticleLibrary* library);
/* A player for an effect or a group; false (and why) if there is none, or no library. */
bool noolith_gpu_particles_create_player(const NoolithGpuParticles* gpu, NoolithStr name, uint32_t seed, NoolithGpuParticlePlayer* out);
void noolith_gpu_particles_destroy_player(const NoolithGpuParticles* gpu, uint32_t player);
/* A command this frame (NOOLITH_GPU_CMD_*, merged): ms with ON_FRAME, the X-Ray matrix and
   velocity with UPDATE_PARENT. */
void noolith_gpu_particles_command(const NoolithGpuParticles* gpu, uint32_t player, uint32_t ops, uint32_t ms, const float matrix[16], const float velocity[3]);
/* The level around a player that collides (copied); null takes it away. */
void noolith_gpu_particles_set_region(const NoolithGpuParticles* gpu, uint32_t player, const NoolithParticleRegion* region);
/* The frame a player was made in (0: none): the card's report counts only from a later one. */
uint64_t noolith_gpu_particles_created_frame(const NoolithGpuParticles* gpu, uint32_t player);
/* The particle slots in use at most so far. */
uint32_t noolith_gpu_particles_slot_count(const NoolithGpuParticles* gpu);
/* This frame's work; false when there is nothing to run (only the report to read back). */
bool noolith_gpu_particles_flush(const NoolithGpuParticles* gpu, bool force_render, NoolithGpuParticleFrame* out);

/* ---- the details: grass, flowers, small stones ------------------------------------------ */

/* A level's level.details. Unlike the rest of the interface these are in Unreal space (cm, X
   forward, Y right, Z up), as the core makes them for Unreal's instanced meshes: slot (sx, sy)
   covers Unreal X [sx * 200, sx * 200 + 200) cm and Y [sy * 200, ...). */
typedef struct NoolithDetails NoolithDetails;
typedef struct NoolithDetailObject
{
    NoolithStr shader;      /* "details\blend" */
    NoolithStr texture;     /* the level's own (levels/<name>/<texture>) or textures/<texture> */
    uint32_t flags;         /* 1: doesn't sway in the wind */
    float min_scale, max_scale;
    size_t vertex_count, index_count;
} NoolithDetailObject;
typedef struct NoolithDetailSlot
{
    int32_t xr_x, xr_z;     /* X-Ray's slot coordinates (sy, sx) */
    float y_base, y_height; /* X-Ray metres */
    uint8_t id[4];          /* each part's object, 0x3F: none */
    float alpha[4][4];      /* each part's four corner densities, 0..255 */
    float sun, hemi;
} NoolithDetailSlot;
typedef struct NoolithDetailInstance
{
    uint32_t object;
    float position[3];      /* on the ground, Unreal cm */
    float yaw;              /* radians about Unreal Z */
    float scale;
    float sun, hemi;        /* the slot's baked light, 0..1 */
} NoolithDetailInstance;
/* The ground under (x, y) between top and bottom (cm): true and its height in *z, or false if
   there is none there that takes grass. */
typedef bool (*NoolithDetailGround)(void* user, float x, float y, float top, float bottom, float* z);
typedef void (*NoolithEachDetailInstance)(void* user, const NoolithDetailInstance* instance);
/* Version 3; null (and why) on bad data. */
NoolithDetails* noolith_details_load(NoolithStr bytes);
void noolith_details_free(NoolithDetails* details);
size_t noolith_details_object_count(const NoolithDetails* details);
/* Its text lives in the handle until its next call that gives text. False: no such index. */
bool noolith_details_object(const NoolithDetails* details, size_t index, NoolithDetailObject* out);
/* An object as an .nmesh (two-sided, masked, with that texture) for Unreal's mesh loader;
   lives in the handle until its next call that gives text. Empty: no such index. */
NoolithStr noolith_details_object_nmesh(const NoolithDetails* details, size_t index, NoolithStr texture_key);
/* min x, min y, max x, max y; false if there are no slots. */
bool noolith_details_slot_range(const NoolithDetails* details, int32_t range[4]);
bool noolith_details_slot_empty(const NoolithDetails* details, int32_t sx, int32_t sy);
/* False outside the slots. */
bool noolith_details_slot(const NoolithDetails* details, int32_t sx, int32_t sy, NoolithDetailSlot* out);
/* cm; 0, 0 outside the slots. */
void noolith_details_slot_height(const NoolithDetails* details, int32_t sx, int32_t sy, float* bottom, float* top);
/* The 16 x 16 dither matrix the densities are compared against, [column][row]: 256 ints,
   living as long as the details. */
const int32_t* noolith_details_dither(const NoolithDetails* details);
/* A slot's instances as the game places them, each handed to each; their number. density:
   the spacing in metres (r__detail_density, 0.3 in the games); height_scale: r__detail_height
   (1). */
size_t noolith_details_generate_slot(const NoolithDetails* details, int32_t sx, int32_t sy, float density, float height_scale, NoolithDetailGround ground, void* ground_user, NoolithEachDetailInstance each, void* each_user);

/* ---- videos and saved games ----------------------------------------------------------- */

/* A video (.ogm: Ogg with a Theora stream), decoded into a BGRA surface: what the UI plays in
   place of a texture that has "textures/<name>.ogm". */
typedef struct NoolithVideo NoolithVideo;
/* From the file's bytes; null (and why) if it has no Theora stream. Its first picture is
   decoded straight away. */
NoolithVideo* noolith_video_open(NoolithStr bytes);
void noolith_video_free(NoolithVideo* video);
/* The alpha video ("<name>#alpha.ogm"), whose brightness becomes the alpha; false if it isn't
   a video of the same size (the video then plays without it). */
bool noolith_video_open_alpha(NoolithVideo* video, NoolithStr bytes);
int32_t noolith_video_width(const NoolithVideo* video);
int32_t noolith_video_height(const NoolithVideo* video);
/* The surface's size: the next powers of two from the video's. */
int32_t noolith_video_surface_width(const NoolithVideo* video);
int32_t noolith_video_surface_height(const NoolithVideo* video);
double noolith_video_fps(const NoolithVideo* video);
uint32_t noolith_video_duration_ms(const NoolithVideo* video);
/* Brings the picture to the frame playing time_ms after the start (looping when looped, else
   holding the last frame); true if the picture changed. */
bool noolith_video_update(NoolithVideo* video, uint32_t time_ms, bool looped);
/* The surface: surface_width x surface_height BGRA bytes, rows top to bottom, the picture in
   its top left corner. Lives until the next update or open_alpha. */
const uint8_t* noolith_video_bgra(const NoolithVideo* video, size_t* size);

/* A saved game: Noolith's own format, named as the games name theirs. */
typedef struct NoolithSavedGame
{
    int32_t version;
    NoolithStr game;         /* "cop_original" */
    NoolithStr level;        /* "zaton" */
    double position[3];      /* the player's feet, in Unreal space (cm) */
    double yaw, pitch;       /* where the view looks (degrees) */
    uint64_t game_time;      /* X-Ray's game time, ms */
    double time_of_day;      /* s */
    NoolithStr weather;
    int32_t difficulty;      /* gd_novice .. gd_master */
    double actor_health;
    NoolithStr real_time;    /* when it was saved: "2026-11-08 06:35:01" */
    NoolithStr actor;        /* noolith_game_actor_json's, empty for none */
    NoolithStr world;        /* noolith_game_world_json's, empty for none */
} NoolithSavedGame;
/* A new saved game's values: version 1, 9 in the morning, the second difficulty, full health,
   no text. */
void noolith_saved_game_init(NoolithSavedGame* save);
/* Writes it (through a file beside it, so a failed write leaves the old one); false (and why)
   if it couldn't. */
bool noolith_saved_game_write(NoolithStr path, const NoolithSavedGame* save);
/* Reads one into out, whose text lives in the handle returned until it is freed; null (and
   why) if the file isn't a saved game Noolith can load. */
typedef struct NoolithSavedGameText NoolithSavedGameText;
NoolithSavedGameText* noolith_saved_game_read(NoolithStr path, NoolithSavedGame* out);
void noolith_saved_game_text_free(NoolithSavedGameText* text);
/* The saved games' extension for a game: ".scop" (Call of Pripyat, Anomaly) or ".sav". Lives
   for ever. */
NoolithStr noolith_saved_game_extension(NoolithStr game);
/* The newest saved game in a folder with that extension: its name without the extension, as
   on disk (UTF-8), handed to each; false if there is none. */
bool noolith_saved_game_last(NoolithStr folder, NoolithStr extension, NoolithEachStr each, void* user);

/* ---- sounds and reverb -------------------------------------------------------------------- */

/* A sound decoded: a whole .ogg (Ogg Vorbis) as 16-bit samples. (NoolithSound is a sound the
   script engine plays, above.) */
typedef struct NoolithDecodedSound NoolithDecodedSound;
/* What X-Ray keeps in a sound file's first Vorbis comment. */
typedef struct NoolithSoundParams
{
    bool from_file;         /* false: the file has none, these are the defaults */
    float min_distance;     /* metres: full volume within this */
    float max_distance;     /* metres: silent beyond this */
    float base_volume;
    uint32_t game_type;
    float max_ai_distance;
} NoolithSoundParams;
typedef struct NoolithSoundInfo
{
    int32_t channels;
    int32_t sample_rate;
    size_t sample_count;    /* of all the channels together */
    NoolithSoundParams params;
} NoolithSoundInfo;
/* Null (and why) if it isn't Ogg Vorbis or has no audio. */
NoolithDecodedSound* noolith_sound_decode(NoolithStr ogg);
void noolith_sound_free(NoolithDecodedSound* sound);
bool noolith_sound_info(const NoolithDecodedSound* sound, NoolithSoundInfo* out);
/* The samples, the channels interleaved; they live as long as the sound. */
const int16_t* noolith_sound_samples(const NoolithDecodedSound* sound, size_t* count);

/* A game's reverb presets (senvironment.xr). */
typedef struct NoolithSoundEnvironments NoolithSoundEnvironments;
/* A preset in X-Ray's units: EAX 2.0 levels in millibels, times in seconds. */
typedef struct NoolithSoundEnvironment
{
    NoolithStr name;
    float room, room_hf, room_rolloff_factor;
    float decay_time, decay_hf_ratio;
    float reflections, reflections_delay;
    float reverb, reverb_delay;
    float environment_size;     /* m */
    float environment_diffusion;
    float air_absorption_hf;    /* mB a metre */
} NoolithSoundEnvironment;
/* The same as OpenAL EFX reverb (linear gains), as Unreal's UReverbEffect has it. */
typedef struct NoolithReverb
{
    float density, diffusion, gain, gain_hf, decay_time, decay_hf_ratio;
    float reflections_gain, reflections_delay, late_gain, late_delay;
    float air_absorption_gain_hf, room_rolloff_factor;
    bool silent;    /* the "identity" preset: no reverb at all */
} NoolithReverb;
/* Presets older than version 3 are left out; null (and why) on bad data. */
NoolithSoundEnvironments* noolith_sound_environments_load(NoolithStr bytes);
void noolith_sound_environments_free(NoolithSoundEnvironments* environments);
size_t noolith_sound_environments_count(const NoolithSoundEnvironments* environments);
/* By name, any case; -1 if there is none. */
int32_t noolith_sound_environments_index_of(const NoolithSoundEnvironments* environments, NoolithStr name);
/* The name lives in the handle until its next call that gives text. False: no such index. */
bool noolith_sound_environments_get(const NoolithSoundEnvironments* environments, size_t index, NoolithSoundEnvironment* out);
bool noolith_sound_environments_reverb(const NoolithSoundEnvironments* environments, size_t index, NoolithReverb* out);

/* A level's level.snd_env: triangles naming the preset on either side. */
typedef struct NoolithSoundEnvironmentGeometry NoolithSoundEnvironmentGeometry;
/* Its presets' names found in the presets given (an unknown one is the first); null (and
   why) on bad data. */
NoolithSoundEnvironmentGeometry* noolith_sound_environment_geometry_load(NoolithStr bytes, const NoolithSoundEnvironments* environments);
void noolith_sound_environment_geometry_free(NoolithSoundEnvironmentGeometry* geometry);
size_t noolith_sound_environment_geometry_triangle_count(const NoolithSoundEnvironmentGeometry* geometry);
/* The preset (an index of the presets it was read with) under a listener: a ray straight
   down. -1 if nothing is below. */
int32_t noolith_sound_environment_geometry_query(const NoolithSoundEnvironmentGeometry* geometry, const float position[3]);

/* ---- textures ---------------------------------------------------------------------------- */

/* How a texture is used (it decides sRGB). */
#define NOOLITH_TEXTURE_ROLE_DIFFUSE 0      /* colour (sRGB) */
#define NOOLITH_TEXTURE_ROLE_BUMP 1         /* X-Ray's *_bump: packed normal and specular */
#define NOOLITH_TEXTURE_ROLE_BUMP_ERROR 2   /* *_bump#: normal error correction and height */
#define NOOLITH_TEXTURE_ROLE_LIGHTMAP 3
#define NOOLITH_TEXTURE_ROLE_MASK 4         /* terrain masks and other data */
#define NOOLITH_TEXTURE_ROLE_DETAIL 5       /* detail textures (sRGB) */
#define NOOLITH_TEXTURE_ROLE_SKY 6          /* sky cube maps (sRGB) */
#define NOOLITH_TEXTURE_ROLE_UI 7           /* interface (sRGB) */
#define NOOLITH_TEXTURE_ROLE_NORMAL 8       /* tangent-space normal maps, e.g. water */

/* An .ntex's top mip, decoded to 8-bit BGRA. */
typedef struct NoolithTexture NoolithTexture;
typedef struct NoolithTextureInfo
{
    uint32_t width, height;
    int32_t role;       /* NOOLITH_TEXTURE_ROLE_* */
    bool srgb;
    bool has_alpha;
} NoolithTextureInfo;
/* Null (and why) for cube maps, volumes and what doesn't decode. */
NoolithTexture* noolith_texture_decode_ntex(NoolithStr ntex);
void noolith_texture_free(NoolithTexture* texture);
bool noolith_texture_info(const NoolithTexture* texture, NoolithTextureInfo* out);
/* width x height BGRA bytes, rows top to bottom; they live as long as the texture. */
const uint8_t* noolith_texture_bgra(const NoolithTexture* texture, size_t* size);

/* ---- the weather ------------------------------------------------------------------------ */

/* X-Ray's day (DAY_LENGTH), s. Times of day are seconds since midnight. */
#define NOOLITH_WEATHER_DAY_LENGTH 86400.0f

/* A game's weathers, ambient sounds, dynamic weather chances and clock, read once from its
   config folder on disk ("configs" or "config"); a folder with none gives no weathers. */
typedef struct NoolithWeatherConfigs NoolithWeatherConfigs;
NoolithWeatherConfigs* noolith_weather_configs_new(NoolithStr config_dir);
void noolith_weather_configs_free(NoolithWeatherConfigs* configs);
/* The weathers' names, lower case, sorted. */
void noolith_weather_configs_each_name(const NoolithWeatherConfigs* configs, NoolithEachStr each, void* user);
typedef struct NoolithGameClock
{
    float time_factor;  /* game seconds a real second */
    float start_time;   /* the time of day a new game starts at */
} NoolithGameClock;
/* alife.ltx's clock (10 game seconds a second from 9 in the morning if it has none). */
bool noolith_weather_configs_clock(const NoolithWeatherConfigs* configs, NoolithGameClock* out);
/* One of an ambient set's sound channels: random sounds around the listener. */
typedef struct NoolithAmbientChannel
{
    const NoolithStr* sounds;
    size_t sound_count;
    float min_distance;  /* metres */
    float max_distance;
    int32_t period[4];   /* ms: the first sound after [0]..[1], then every [2]..[3] */
} NoolithAmbientChannel;
typedef void (*NoolithEachAmbientChannel)(void* user, const NoolithAmbientChannel* channel);
/* The channels of an ambient set (as the weather names it), one at a time; the channel and
   its text live for the call. */
void noolith_weather_configs_each_ambient_channel(const NoolithWeatherConfigs* configs, NoolithStr ambient, NoolithEachAmbientChannel each, void* user);
/* Whether the game has dynamic weather chances (Call of Pripyat). */
bool noolith_weather_configs_has_dynamic(const NoolithWeatherConfigs* configs);
/* The next dynamic weather by its chances for a random number 0..1; empty if there are none.
   Lives in the configs until their next call that gives text. */
NoolithStr noolith_weather_configs_pick_dynamic(const NoolithWeatherConfigs* configs, float random);
/* A new game hour has begun between two times of day (when the dynamic weather picks). */
bool noolith_weather_hour_changed(float previous_time, float time);
/* "9:00:00" or "21:30" as seconds since midnight; false if it isn't a time. */
bool noolith_weather_parse_time(NoolithStr text, float* seconds);

/* A weather being played: CEnvironment's state, blending the weather's hours. */
typedef struct NoolithWeatherCycle NoolithWeatherCycle;
typedef struct NoolithWeatherMix
{
    float time;
    float sun_color[3];
    float sun_dir[3];       /* the way the sunlight goes (y < 0) */
    float hemi_color[3];
    float ambient_color[3];
    float sky_color[3];
    float fog_color[3];
    float fog_density;
    float fog_distance;
    float fog_near;         /* where the fog starts, metres */
    float fog_far;          /* and where it is full */
    float far_plane;
    float rain_density;
    float sky_rotation;
    float clouds_rotation;
    float clouds_color[4];
    float sun_azimuth;
    NoolithStr sky_texture[2];     /* the two hours' sky cube maps, mixed by blend */
    NoolithStr clouds_texture[2];  /* and their clouds */
    float blend;
    NoolithStr ambient;     /* the nearer hour's ambient set */
} NoolithWeatherMix;
NoolithWeatherCycle* noolith_weather_cycle_new(void);
void noolith_weather_cycle_free(NoolithWeatherCycle* cycle);
/* Sets a weather of the configs (any case): at once when forced, else over to it from its next
   hour. False (and why) if there is no such weather; key_count (if not null) gets its hours. */
bool noolith_weather_cycle_set(const NoolithWeatherCycle* cycle, const NoolithWeatherConfigs* configs, NoolithStr name, bool forced, size_t* key_count);
/* The hours to blend are chosen again (after the clock jumps). */
void noolith_weather_cycle_invalidate(const NoolithWeatherCycle* cycle);
bool noolith_weather_cycle_has_weather(const NoolithWeatherCycle* cycle);
/* The weather's name as set; lives in the cycle until its next call that gives text. */
NoolithStr noolith_weather_cycle_name(const NoolithWeatherCycle* cycle);
/* The weather at a time of day; its text lives in the cycle until its next call that gives
   text. False if it has no weather. */
bool noolith_weather_cycle_evaluate(const NoolithWeatherCycle* cycle, float time_of_day, NoolithWeatherMix* out);

/* ---- anomalies and other zones ---------------------------------------------------------- */

#define NOOLITH_ZONE_KIND_CUSTOM 0
#define NOOLITH_ZONE_KIND_MOSQUITO_BALD 1   /* springboard, acid fog, ... */
#define NOOLITH_ZONE_KIND_MINCER 2          /* whirligig, vortex */
#define NOOLITH_ZONE_KIND_RADIOACTIVE 3
#define NOOLITH_ZONE_KIND_HAIRS 4           /* burning fuzz, rusty hair */
#define NOOLITH_ZONE_KIND_AMEBA 5
#define NOOLITH_ZONE_KIND_TORRID 6
#define NOOLITH_ZONE_KIND_NO_GRAVITY 7
#define NOOLITH_ZONE_KIND_CAMPFIRE 8

#define NOOLITH_ZONE_STATE_IDLE 0
#define NOOLITH_ZONE_STATE_AWAKING 1
#define NOOLITH_ZONE_STATE_BLOWOUT 2
#define NOOLITH_ZONE_STATE_ACCUMULATE 3
#define NOOLITH_ZONE_STATE_DISABLED 4

#define NOOLITH_ZONE_LIFT_RAISE 0
#define NOOLITH_ZONE_LIFT_RELEASE 1
#define NOOLITH_ZONE_LIFT_THROW 2

/* A zone placed on the level (X-Ray's CCustomZone and its kinds). X-Ray space. */
typedef struct NoolithZone NoolithZone;
typedef struct NoolithZoneInfo
{
    int32_t kind;               /* NOOLITH_ZONE_KIND_* */
    int32_t state;              /* NOOLITH_ZONE_STATE_* */
    bool enabled;
    bool is_on;
    float position[3];
    float centre[3];            /* its shapes' bounding sphere */
    float radius;
    float max_power;
    float time;                 /* s since it was placed */
    NoolithStr visual;          /* a visual zone's model, its idle and its blowout cycles */
    NoolithStr startup_animation;
    NoolithStr attack_animation;
    NoolithStr idle_particles;  /* what plays while it's on */
    NoolithStr idle_sound;
    NoolithStr disabled_particles;  /* and while it's off */
    NoolithStr disabled_sound;
    NoolithStr idle_light_animation;    /* lanims.xr's */
    float light_height;         /* the lights' height above its position */
} NoolithZoneInfo;
/* An object near the zone this frame, as the front end sees it. */
typedef struct NoolithZoneObject
{
    uint32_t id;
    float position[3];
    float centre[3];
    float radius, mass, speed;
    bool creature, alive, actor, artefact, bolt;
    bool physics;               /* a body the physics moves */
} NoolithZoneObject;
typedef struct NoolithZoneHit
{
    uint32_t id;
    NoolithHit hit;
} NoolithZoneHit;
typedef struct NoolithZonePull
{
    uint32_t id;
    float direction[3];
    float velocity;             /* m/s added to a living creature's own this frame */
    float impulse;              /* a body's push */
} NoolithZonePull;
typedef struct NoolithZoneLift
{
    int32_t kind;               /* NOOLITH_ZONE_LIFT_* */
    uint32_t id;
    float target[3];
    float strength;
    uint32_t time;              /* ms */
    float direction[3];
    float impulse;
} NoolithZoneLift;
typedef struct NoolithZoneEffect
{
    NoolithStr particles, sound;
    float position[3];
    uint32_t object;            /* 0: at the place, else on that object */
} NoolithZoneEffect;
typedef struct NoolithZoneObjectParticles
{
    uint32_t id;
    NoolithStr particles;
    bool start;                 /* false: stop them */
} NoolithZoneObjectParticles;
typedef struct NoolithZoneArtefact
{
    NoolithStr section;
    float position[3], direction[3];
    float impulse;
    NoolithStr particles, sound;
} NoolithZoneArtefact;
typedef struct NoolithZoneGravity
{
    uint32_t id;
    bool on;
} NoolithZoneGravity;
typedef struct NoolithZoneSpeedLimit
{
    uint32_t id;
    float speed;                /* m/s */
} NoolithZoneSpeedLimit;
/* What a zone did; the lists live in the zone until its next call that gives a frame. */
typedef struct NoolithZoneFrame
{
    const NoolithZoneHit* hits; size_t hit_count;
    const NoolithZonePull* pulls; size_t pull_count;
    const NoolithZoneLift* lifts; size_t lift_count;
    const NoolithZoneEffect* effects; size_t effect_count;
    const NoolithZoneObjectParticles* object_particles; size_t object_particle_count;
    const NoolithZoneArtefact* artefacts; size_t artefact_count;
    const NoolithZoneGravity* gravity; size_t gravity_count;
    const NoolithZoneSpeedLimit* speed_limits; size_t speed_limit_count;
    const uint32_t* entered; size_t entered_count;
    const uint32_t* left; size_t left_count;
    NoolithStr animation;       /* a visual zone's cycle to play now (empty: as it is) */
    bool idle_changed;          /* switched on or off: its idle effects follow enabled */
    float wind;                 /* the wind while its blowout wind blows (-1: no change) */
    bool wind_stopped;          /* the wind goes back to what it was */
    bool blowout_light_started;
    bool state_changed;
} NoolithZoneFrame;
/* A zone from a level.spawn object: its section of system.ltx (whose class says whether it is
   a zone), its spawn state and version (NoolithSpawnObject's) and where it is (X-Ray position
   and o_Angle). Null, and why, when it isn't a zone the game can use. */
NoolithZone* noolith_zone_new(const NoolithIni* system_ini, NoolithStr section, NoolithStr spawn_state, uint16_t version, const float position[3], const float angles[3]);
void noolith_zone_free(NoolithZone* zone);
/* The zone kind of a section's class ("ZS_MBALD", any case), as noolith_zone_new reads it:
   NOOLITH_ZONE_KIND_*, or -1 if it isn't an anomaly's. */
int32_t noolith_zone_kind_of_class(NoolithStr class_name);
/* Its text lives in the zone until its next call that gives text. */
bool noolith_zone_info(const NoolithZone* zone, NoolithZoneInfo* out);
/* A frame: dt seconds, the objects near it (those touching it count) and the camera. */
bool noolith_zone_update(const NoolithZone* zone, float delta_seconds, const NoolithZoneObject* nearby, size_t nearby_count, const float camera[3], NoolithZoneFrame* out);
/* A bullet went through it at a point: its entrance particles and sound there. */
bool noolith_zone_bullet_hit(const NoolithZone* zone, const float point[3], NoolithZoneFrame* out);
/* Switched on or off (by the scripts). */
bool noolith_zone_turn(const NoolithZone* zone, bool on, NoolithZoneFrame* out);
/* The blowout's flash: colour (faded) and range (m) at the position plus the light's height;
   false if it's out. */
bool noolith_zone_blowout_light(const NoolithZone* zone, float color[3], float* range);
/* The idle light's range this frame (a new one each time it is asked for) and height; false
   if it has none or it's off. Its colour is its light animation's. */
bool noolith_zone_idle_light(const NoolithZone* zone, float* range, float* height);
/* How much the camera's effector shows (0..1), less the outfit's protection from its hit. */
float noolith_zone_effector_factor(const NoolithZone* zone, const float camera[3], float protection);
/* A campfire's fire, fading in over three seconds once lit (0..1). */
float noolith_zone_campfire_fade(const NoolithZone* zone);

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
