/* A level's spawn and static particles through the interface, and X-Ray's angles as Unreal
   transforms. tests/c_programs.rs does the same with the data crate directly.
   Usage: spawn spawn <level.spawn> | spawn particles <level.ps_static> | spawn angles */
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

static void print_floats(const char* name, const float* v, int count)
{
    printf(" %s", name);
    for (int i = 0; i < count; ++i)
    {
        printf(" %.9g", v[i]);
    }
}

static void print_string(void* user, NoolithStr text)
{
    (void)user;
    printf(" [%.*s]", (int)text.size, text.data);
}

int main(int argc, char** argv)
{
    if (argc >= 2 && strcmp(argv[1], "angles") == 0)
    {
        const float angles[5][3] = {{0, 0, 0}, {0.5f, 1.25f, -0.75f}, {-1.5f, 3.0f, 0.1f}, {3.14159265f, -2.0f, 6.0f}, {0.0001f, -0.0002f, 0.0003f}};
        const float positions[2][3] = {{0, 0, 0}, {12.5f, -3.25f, 100.0f}};
        for (int a = 0; a < 5; ++a)
        {
            for (int p = 0; p < 2; ++p)
            {
                float out[12];
                noolith_xray_angles_to_unreal(angles[a], positions[p], out);
                print_floats("angles", out, 12);
                printf("\n");
            }
        }
        float matrix[16];
        for (int i = 0; i < 16; ++i)
        {
            matrix[i] = (float)(i * 7 % 11) * 0.25f - 1.0f;
        }
        float out[12];
        noolith_xray_matrix_to_unreal(matrix, out);
        print_floats("matrix", out, 12);
        printf("\ndone\n");
        return 0;
    }
    if (argc < 3)
    {
        return 2;
    }
    size_t size = 0;
    unsigned char* bytes = read_file(argv[2], &size);
    NoolithStr data = {(const char*)bytes, size};
    if (strcmp(argv[1], "spawn") == 0)
    {
        NoolithLevelSpawn* spawn = noolith_level_spawn_read(data);
        size_t count = noolith_level_spawn_count(spawn);
        printf("objects %zu\n", count);
        for (size_t i = 0; i <= count; ++i)
        {
            NoolithSpawnObject o;
            if (!noolith_level_spawn_get(spawn, i, &o))
            {
                printf("%zu: none\n", i);
                continue;
            }
            uint64_t hash = 14695981039346656037ull;
            for (size_t k = 0; k < o.state.size; ++k)
            {
                hash = (hash ^ (unsigned char)o.state.data[k]) * 1099511628211ull;
            }
            printf("%zu: %.*s %.*s v%u id %u parent %u", i, (int)o.section.size, o.section.data, (int)o.name.size, o.name.data, o.version, o.id, o.parent);
            print_floats("at", o.position, 3);
            print_floats("angles", o.angles, 3);
            print_floats("transform", o.transform, 12);
            printf(" state %zu %016llx strings %zu:", o.state.size, (unsigned long long)hash, o.string_count);
            noolith_level_spawn_each_string(spawn, i, print_string, NULL);
            printf("\n");
        }
        noolith_level_spawn_free(spawn);
    }
    else
    {
        NoolithStaticParticles* particles = noolith_static_particles_read(data);
        size_t count = noolith_static_particles_count(particles);
        printf("particles %zu\n", count);
        for (size_t i = 0; i <= count; ++i)
        {
            NoolithStr effect;
            float transform[12];
            if (!noolith_static_particles_get(particles, i, &effect, transform))
            {
                printf("%zu: none\n", i);
                continue;
            }
            printf("%zu: %.*s", i, (int)effect.size, effect.data);
            print_floats("transform", transform, 12);
            printf("\n");
        }
        noolith_static_particles_free(particles);
    }
    free(bytes);
    printf("done\n");
    return 0;
}
