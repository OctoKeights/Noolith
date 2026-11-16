/* The weather through the interface: a game's weathers, clock, dynamic chances and ambient
   sounds, and each weather blended through the day, at once and turning into the next.
   tests/c_programs.rs does the same with the data crate directly. Usage: weather <config dir> */
#include "noolith.h"

#include <stdio.h>
#include <string.h>

#define MAX_NAMES 256

static char names[MAX_NAMES][128];
static int name_count = 0;

static void add_name(void* user, NoolithStr text)
{
    (void)user;
    if (name_count < MAX_NAMES && text.size < sizeof names[0])
    {
        memcpy(names[name_count], text.data, text.size);
        names[name_count][text.size] = 0;
        ++name_count;
    }
}

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

static void print_channel(void* user, const NoolithAmbientChannel* channel)
{
    (void)user;
    printf("  channel %zu sounds, %.9g..%.9g m, %d %d %d %d:", channel->sound_count, channel->min_distance, channel->max_distance,
        channel->period[0], channel->period[1], channel->period[2], channel->period[3]);
    for (size_t i = 0; i < channel->sound_count; ++i)
    {
        printf(" %.*s", (int)channel->sounds[i].size, channel->sounds[i].data);
    }
    printf("\n");
}

static void print3(const char* name, const float v[3])
{
    printf(" %s %.9g %.9g %.9g", name, v[0], v[1], v[2]);
}

static void print_mix(const NoolithWeatherMix* m)
{
    printf(" t %.9g", m->time);
    print3("sun", m->sun_color);
    print3("dir", m->sun_dir);
    print3("hemi", m->hemi_color);
    print3("amb", m->ambient_color);
    print3("sky", m->sky_color);
    print3("fog", m->fog_color);
    printf(" fog %.9g %.9g %.9g %.9g far %.9g rain %.9g rot %.9g %.9g clouds %.9g %.9g %.9g %.9g az %.9g blend %.9g",
        m->fog_density, m->fog_distance, m->fog_near, m->fog_far, m->far_plane, m->rain_density, m->sky_rotation, m->clouds_rotation,
        m->clouds_color[0], m->clouds_color[1], m->clouds_color[2], m->clouds_color[3], m->sun_azimuth, m->blend);
    printf(" sky %.*s|%.*s clouds %.*s|%.*s ambient %.*s\n", (int)m->sky_texture[0].size, m->sky_texture[0].data, (int)m->sky_texture[1].size,
        m->sky_texture[1].data, (int)m->clouds_texture[0].size, m->clouds_texture[0].data, (int)m->clouds_texture[1].size, m->clouds_texture[1].data,
        (int)m->ambient.size, m->ambient.data);
}

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        return 2;
    }
    NoolithWeatherConfigs* configs = noolith_weather_configs_new(str(argv[1]));
    noolith_weather_configs_each_name(configs, add_name, NULL);
    printf("weathers %d:", name_count);
    for (int i = 0; i < name_count; ++i)
    {
        printf(" %s", names[i]);
    }
    printf("\n");
    NoolithGameClock clock;
    bool has_clock = noolith_weather_configs_clock(configs, &clock);
    printf("clock %d: x%.9g from %.9g\n", has_clock, clock.time_factor, clock.start_time);
    bool dynamic = noolith_weather_configs_has_dynamic(configs);
    printf("dynamic %d:", dynamic);
    for (int i = 0; i <= 8; ++i)
    {
        NoolithStr next = noolith_weather_configs_pick_dynamic(configs, (float)i / 8.0f);
        printf(" %.*s", (int)next.size, next.data);
    }
    printf("\n");
    printf("hour changed %d %d %d %d\n", noolith_weather_hour_changed(3599.0f, 3600.0f), noolith_weather_hour_changed(3600.0f, 7199.5f),
        noolith_weather_hour_changed(86399.0f, 0.5f), noolith_weather_hour_changed(10.0f, 10.0f));
    const char* times[] = {"9:00:00", "21:30", "0:0", "24:00", "1:2:3:4", "x:00", "12", ""};
    for (int i = 0; i < 8; ++i)
    {
        float seconds = -1.0f;
        bool parsed = noolith_weather_parse_time(str(times[i]), &seconds);
        printf("time \"%s\": %d %.9g\n", times[i], parsed, seconds);
    }

    NoolithWeatherCycle* cycle = noolith_weather_cycle_new();
    NoolithWeatherMix mix;
    bool evaluated = noolith_weather_cycle_evaluate(cycle, 0.0f, &mix);
    printf("empty cycle: weather %d evaluated %d\n", noolith_weather_cycle_has_weather(cycle), evaluated);
    printf("no such weather %d\n", noolith_weather_cycle_set(cycle, configs, str("no such weather"), true, NULL));
    for (int i = 0; i < name_count; ++i)
    {
        size_t keys = 0;
        bool set = noolith_weather_cycle_set(cycle, configs, str(names[i]), true, &keys);
        NoolithStr name = noolith_weather_cycle_name(cycle);
        printf("%s: set %d, %zu hours, name %.*s\n", names[i], set, keys, (int)name.size, name.data);
        if (!set)
        {
            continue;
        }
        for (int step = 0; step < 9; ++step)
        {
            float t = (float)step * 9700.0f + 1234.5f;
            if (noolith_weather_cycle_evaluate(cycle, t, &mix))
            {
                printf(" at %.9g:", t);
                print_mix(&mix);
            }
        }
        /* The ambient set of the last hour. */
        char ambient[256];
        size_t size = mix.ambient.size < sizeof ambient - 1 ? mix.ambient.size : sizeof ambient - 1;
        memcpy(ambient, mix.ambient.data, size);
        ambient[size] = 0;
        printf(" ambient %s:\n", ambient);
        noolith_weather_configs_each_ambient_channel(configs, str(ambient), print_channel, NULL);
        /* Turning into the next weather over the coming hours. */
        const char* next = names[(i + 1) % name_count];
        bool turned = noolith_weather_cycle_set(cycle, configs, str(next), false, NULL);
        printf(" turning to %s %d\n", next, turned);
        for (int step = 0; step < 6; ++step)
        {
            float t = 80000.0f + (float)step * 1500.0f;
            if (t >= NOOLITH_WEATHER_DAY_LENGTH)
            {
                t -= NOOLITH_WEATHER_DAY_LENGTH;
            }
            if (noolith_weather_cycle_evaluate(cycle, t, &mix))
            {
                printf(" at %.9g:", t);
                print_mix(&mix);
            }
        }
        noolith_weather_cycle_invalidate(cycle);
        if (noolith_weather_cycle_evaluate(cycle, 43200.0f, &mix))
        {
            printf(" invalidated, noon:");
            print_mix(&mix);
        }
    }
    noolith_weather_cycle_free(cycle);
    noolith_weather_configs_free(configs);
    printf("done\n");
    return 0;
}
