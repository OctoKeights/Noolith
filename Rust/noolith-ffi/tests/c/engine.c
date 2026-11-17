/*
 * The script engine and its host table through the C interface, on a small made-up game:
 *
 *   engine <data folder>
 *
 * Each host function the scripts reach prints what it was given; what the program prints is
 * checked by the tests (tests/c/engine.expected).
 */
#include "noolith.h"

#include <stdio.h>
#include <string.h>

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

#define P(s) (int)(s).size, (s).data

static uint32_t clock_ms = 1000;

static void host_log(void* user, int32_t level, NoolithStr text)
{
    (void)user;
    const char* names[] = {"detail", "info", "warning", "error"};
    printf("log %s: %.*s\n", level >= 0 && level < 4 ? names[level] : "?", P(text));
}
static uint32_t host_time_global(void* user) { (void)user; return clock_ms; }
static float host_time_of_day(void* user) { (void)user; return 10.0f * 3600.0f + 30.0f * 60.0f; }
static bool host_camera(void* user, NoolithCamera* out)
{
    (void)user;
    out->position[0] = 1.0f; out->position[1] = 2.0f; out->position[2] = 3.0f;
    out->fov = 55.0f;
    out->width = 800;
    out->height = 600;
    return true;
}
static bool host_execute_console(void* user, NoolithStr command) { (void)user; printf("console %.*s\n", P(command)); return true; }
static bool host_set_weather(void* user, NoolithStr name, bool now) { (void)user; printf("set_weather %.*s %d\n", P(name), now); return true; }
static bool host_weather_name(void* user, NoolithBuffer* out) { (void)user; noolith_buffer_set(out, str("w_clear")); return true; }
static void host_set_input_enabled(void* user, bool enabled) { (void)user; printf("input %d\n", enabled); }
static void host_post_process(void* user, int32_t id, NoolithStr file, bool cyclic) { (void)user; printf("ppe %d '%.*s' %d\n", id, P(file), cyclic); }
static uint32_t host_start_sound(void* user, const NoolithSound* s)
{
    (void)user;
    printf("start_sound %.*s positioned %d at %g %g %g looped %d delay %g volume %g tails %zu", P(s->name), s->positioned, s->position[0], s->position[1], s->position[2], s->looped, s->delay, s->volume, s->tail_count);
    for (size_t i = 0; i < s->tail_count; ++i) printf(" %.*s", P(s->tails[i]));
    printf("\n");
    return 7;
}
static void host_stop_sound(void* user, uint32_t handle, bool deferred) { (void)user; printf("stop_sound %u %d\n", handle, deferred); }
static bool host_sound_playing(void* user, uint32_t handle) { (void)user; return handle == 7; }
static uint32_t host_sound_length(void* user, NoolithStr name) { (void)user; return (uint32_t)name.size * 100; }
static uint32_t host_start_particles(void* user, NoolithStr name, const float* p) { (void)user; printf("start_particles %.*s at %g %g %g\n", P(name), p[0], p[1], p[2]); return 9; }
static void host_stop_particles(void* user, uint32_t handle, bool deferred) { (void)user; printf("stop_particles %u %d\n", handle, deferred); }
static void host_remove_particles(void* user, uint32_t handle) { (void)user; printf("remove_particles %u\n", handle); }

static void each_result(void* user, NoolithStr text)
{
    (void)user;
    printf("  = %.*s\n", P(text));
}

static void each_name(void* user, NoolithStr text)
{
    (void)user;
    printf(" %.*s", P(text));
}

/* The error's first line (a traceback names addresses), or the line's end. */
static void print_first_line_of_error(bool failed)
{
    if (!failed)
    {
        printf("\n");
        return;
    }
    NoolithStr error = noolith_last_error();
    size_t line = 0;
    while (line < error.size && error.data[line] != '\n') ++line;
    printf(": %.*s\n", (int)line, error.data);
}

static void run(NoolithEngine* engine, const char* code)
{
    printf("run %s\n", code);
    if (!noolith_engine_run_string(engine, str(code), each_result, NULL))
    {
        /* (the first line: a traceback names addresses) */
        NoolithStr error = noolith_last_error();
        size_t line = 0;
        while (line < error.size && error.data[line] != '\n') ++line;
        printf("  failed: %.*s\n", (int)line, error.data);
    }
}

int main(int argc, char** argv)
{
    if (argc != 2)
        return 2;
    NoolithScriptHost host;
    memset(&host, 0, sizeof host);
    host.log = host_log;
    host.time_global = host_time_global;
    host.time_of_day = host_time_of_day;
    host.camera = host_camera;
    host.execute_console = host_execute_console;
    host.set_weather = host_set_weather;
    host.weather_name = host_weather_name;
    host.set_input_enabled = host_set_input_enabled;
    host.post_process_effector = host_post_process;
    host.start_sound = host_start_sound;
    host.stop_sound = host_stop_sound;
    host.sound_playing = host_sound_playing;
    host.sound_length = host_sound_length;
    host.start_particles = host_start_particles;
    host.stop_particles = host_stop_particles;
    host.remove_particles = host_remove_particles;

    NoolithEngine* engine = noolith_engine_new(str(argv[1]), &host, NOOLITH_ENGINE_ASSUME_SOUNDS);
    /* (One call to the engine a statement: C leaves the order of a call's arguments open.) */
    bool started = noolith_engine_start(engine);
    printf("start %d %d\n", started, noolith_engine_is_started(engine));
    printf("scripts:");
    noolith_engine_each_script_name(engine, each_name, NULL);
    printf("\n");
    const char* scripts[] = {"hello", "broken", "no_such_script"};
    for (int i = 0; i < 3; ++i)
    {
        bool compiled = noolith_engine_compile_script(engine, str(scripts[i]));
        printf("compile %s %d", scripts[i], compiled);
        print_first_line_of_error(!compiled);
        bool ran = noolith_engine_run_script(engine, str(scripts[i]));
        printf("run %s %d", scripts[i], ran);
        print_first_line_of_error(!ran);
    }
    const char* functions[] = {"hello.hi", "hello.fails", "hello.none", "printf"};
    for (int i = 0; i < 4; ++i)
    {
        bool called = noolith_engine_call_function(engine, str(functions[i]));
        printf("call %s %d", functions[i], called);
        print_first_line_of_error(!called);
    }
    printf("tutorial none %d\n", noolith_engine_start_tutorial(engine, str("no_such_tutorial")));
    run(engine, "log('hello from the scripts') return 1, 'two', true, nil");
    run(engine, "return time_global()");
    run(engine, "local t = game.get_game_time() return t:dateToString(game.CTime.DateToDay), t:timeToString(game.CTime.TimeToMinutes)");
    run(engine, "return device().cam_pos.x, device().cam_pos.z, device().fov, device().width, device().height");
    run(engine, "get_console():execute('noolith_test 1 2')");
    run(engine, "level.set_weather('w_rain', true) return level.get_weather()");
    run(engine, "level.disable_input() level.enable_input()");
    run(engine, "level.add_pp_effector('blink.ppe', 2011, false) level.remove_pp_effector(2011)");
    run(engine, "s = sound_object('ambient\\\\wind') s:attach_tail('ambient\\\\after') s:play_at_pos(nil, vector():set(4, 5, 6), 0.5) return s:playing(), s:length()");
    run(engine, "s:stop()");
    run(engine, "p = particles_object('anomaly\\\\spark') p:play_at_pos(vector():set(7, 8, 9)) p:stop_deffered() p = nil collectgarbage()");
    run(engine, "error('boom')");
    run(engine, "this is not lua");

    NoolithObjectSpawn spawn;
    memset(&spawn, 0, sizeof spawn);
    spawn.id = 12;
    spawn.name = str("dummy_12");
    spawn.section = str("dummy");
    spawn.clsid = -1;
    spawn.direction[2] = 1.0f;
    printf("spawn %d\n", noolith_engine_spawn_object(engine, &spawn));
    bool has = noolith_engine_has_object(engine, 12), other = noolith_engine_has_object(engine, 13), running = noolith_engine_object_running(engine, 12);
    printf("has %d %d running %d\n", has, other, running);
    float at[3] = {1.0f, 0.0f, 0.0f}, dir[3] = {0.0f, 0.0f, 1.0f};
    for (int i = 0; i < 3; ++i)
    {
        clock_ms += 50;
        printf("update %d\n", noolith_engine_update_object(engine, 12, 50, at, dir));
    }
    printf("update missing %d\n", noolith_engine_update_object(engine, 13, 50, at, dir));
    bool destroyed = noolith_engine_destroy_object(engine, 12);
    bool again = noolith_engine_destroy_object(engine, 12);
    printf("destroy %d %d\n", destroyed, again);

    bool game = noolith_engine_start_game(engine);
    printf("new game %d: %.*s\n", game, P(noolith_last_error()));
    bool alife = noolith_engine_has_alife(engine);
    size_t tasks = noolith_engine_each_task(engine, NULL, NULL), news = noolith_engine_each_news(engine, NULL, NULL), missing = noolith_engine_each_missing_api(engine, NULL, NULL);
    printf("alife %d tasks %zu news %zu missing %zu\n", alife, tasks, news, missing);
    noolith_engine_each_missing_api(engine, each_result, NULL);
    NoolithPostProcess pp;
    bool updated = noolith_engine_update_post_effectors(engine, 0.03f, &pp);
    printf("post-process %d identity %d noise_fps %g playing %zu\n", updated, pp.identity, pp.noise_fps, noolith_engine_post_effectors_playing(engine));
    started = noolith_engine_start(NULL);
    printf("null engine %d '%.*s'\n", started, P(noolith_last_error()));
    noolith_engine_free(engine);
    printf("freed\n");
    return 0;
}
