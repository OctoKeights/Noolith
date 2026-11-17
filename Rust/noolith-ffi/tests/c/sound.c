/* Sounds and reverb through the interface. tests/c_programs.rs does the same with the data
   crate directly.
   Usage: sound decode <file.ogg>...
          sound environments <senvironment.xr> [<level.snd_env>] */
#include "noolith.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned char* read_file(const char* path, size_t* size)
{
    *size = 0;
    FILE* file = fopen(path, "rb");
    if (!file)
    {
        return NULL;
    }
    fseek(file, 0, SEEK_END);
    long length = ftell(file);
    fseek(file, 0, SEEK_SET);
    unsigned char* bytes = malloc(length > 0 ? (size_t)length : 1);
    *size = fread(bytes, 1, (size_t)length, file);
    fclose(file);
    return bytes;
}

static void print_error(void)
{
    NoolithStr error = noolith_last_error();
    printf("error: %.*s\n", (int)error.size, error.data);
}

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

static void decode(const char* path)
{
    size_t size = 0;
    unsigned char* bytes = read_file(path, &size);
    NoolithStr ogg = {(const char*)bytes, size};
    NoolithDecodedSound* sound = noolith_sound_decode(ogg);
    if (!sound)
    {
        print_error();
        free(bytes);
        return;
    }
    NoolithSoundInfo info;
    noolith_sound_info(sound, &info);
    size_t count = 0;
    const int16_t* samples = noolith_sound_samples(sound, &count);
    uint64_t hash = 14695981039346656037ull;
    for (size_t i = 0; i < count; ++i)
    {
        uint16_t s = (uint16_t)samples[i];
        hash = (hash ^ (s & 0xFF)) * 1099511628211ull;
        hash = (hash ^ (s >> 8)) * 1099511628211ull;
    }
    printf("%d channels %d Hz %zu samples (%zu) %016llx; from file %d, %.9g..%.9g m, volume %.9g, type %u, ai %.9g\n", info.channels, info.sample_rate,
        info.sample_count, count, (unsigned long long)hash, info.params.from_file, info.params.min_distance, info.params.max_distance,
        info.params.base_volume, info.params.game_type, info.params.max_ai_distance);
    noolith_sound_free(sound);
    free(bytes);
}

static void environments(const char* path, const char* geometry_path)
{
    size_t size = 0;
    unsigned char* bytes = read_file(path, &size);
    NoolithStr data = {(const char*)bytes, size};
    NoolithSoundEnvironments* library = noolith_sound_environments_load(data);
    free(bytes);
    if (!library)
    {
        print_error();
        return;
    }
    size_t count = noolith_sound_environments_count(library);
    printf("presets %zu\n", count);
    for (size_t i = 0; i <= count; ++i)
    {
        NoolithSoundEnvironment e;
        NoolithReverb r;
        if (!noolith_sound_environments_get(library, i, &e) || !noolith_sound_environments_reverb(library, i, &r))
        {
            printf("%zu: none\n", i);
            continue;
        }
        char name[256];
        size_t length = e.name.size < sizeof name - 1 ? e.name.size : sizeof name - 1;
        memcpy(name, e.name.data, length);
        name[length] = 0;
        int32_t found = noolith_sound_environments_index_of(library, str(name));
        printf("%zu: %s (%d) %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g\n", i, name, found, e.room, e.room_hf,
            e.room_rolloff_factor, e.decay_time, e.decay_hf_ratio, e.reflections, e.reflections_delay, e.reverb, e.reverb_delay,
            e.environment_size, e.environment_diffusion, e.air_absorption_hf);
        printf("   reverb %d %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g\n", r.silent, r.density, r.diffusion, r.gain, r.gain_hf,
            r.decay_time, r.decay_hf_ratio, r.reflections_gain, r.reflections_delay, r.late_gain, r.late_delay, r.air_absorption_gain_hf,
            r.room_rolloff_factor);
    }
    printf("no such preset %d\n", noolith_sound_environments_index_of(library, str("no such preset")));
    if (geometry_path)
    {
        bytes = read_file(geometry_path, &size);
        NoolithStr geometry_data = {(const char*)bytes, size};
        NoolithSoundEnvironmentGeometry* geometry = noolith_sound_environment_geometry_load(geometry_data, library);
        free(bytes);
        if (!geometry)
        {
            print_error();
        }
        else
        {
            printf("triangles %zu:", noolith_sound_environment_geometry_triangle_count(geometry));
            for (int x = -1; x <= 22; x += 3)
            {
                for (int z = -1; z <= 22; z += 3)
                {
                    for (int y = 0; y <= 8; y += 2)
                    {
                        float at[3] = {(float)x + 0.25f, (float)y + 0.5f, (float)z + 0.75f};
                        printf(" %d", noolith_sound_environment_geometry_query(geometry, at));
                    }
                }
            }
            printf("\n");
            noolith_sound_environment_geometry_free(geometry);
        }
    }
    noolith_sound_environments_free(library);
}

int main(int argc, char** argv)
{
    if (argc >= 3 && strcmp(argv[1], "decode") == 0)
    {
        for (int i = 2; i < argc; ++i)
        {
            decode(argv[i]);
        }
    }
    else if (argc >= 3 && strcmp(argv[1], "environments") == 0)
    {
        environments(argv[2], argc > 3 ? argv[3] : NULL);
    }
    else
    {
        return 2;
    }
    printf("done\n");
    return 0;
}
