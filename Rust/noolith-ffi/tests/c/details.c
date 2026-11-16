/* A level's details through the interface: the objects, their meshes, the slots and the
   instances placed in each. tests/c_programs.rs does the same with the data crate directly.
   Usage: details <level.details> */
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

static uint64_t fnv(const unsigned char* bytes, size_t size)
{
    uint64_t hash = 14695981039346656037ull;
    for (size_t i = 0; i < size; ++i)
    {
        hash = (hash ^ bytes[i]) * 1099511628211ull;
    }
    return hash;
}

/* Ground a quarter of the way up the slot, sloping along x, and none where x is a multiple of
   seven metres. */
static bool ground(void* user, float x, float y, float top, float bottom, float* z)
{
    (void)y;
    int* calls = user;
    ++*calls;
    if ((int)(x / 100.0f) % 7 == 0)
    {
        return false;
    }
    *z = bottom + (top - bottom) * 0.25f + x * 0.001f;
    return true;
}

static void print_instance(void* user, const NoolithDetailInstance* i)
{
    (void)user;
    printf("  %u at %.9g %.9g %.9g yaw %.9g scale %.9g light %.9g %.9g\n", i->object, i->position[0], i->position[1], i->position[2], i->yaw, i->scale, i->sun, i->hemi);
}

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        return 2;
    }
    size_t size = 0;
    unsigned char* bytes = read_file(argv[1], &size);
    NoolithStr data = {(const char*)bytes, size};
    NoolithDetails* details = noolith_details_load(data);
    free(bytes);
    if (!details)
    {
        NoolithStr error = noolith_last_error();
        printf("error: %.*s\ndone\n", (int)error.size, error.data);
        return 0;
    }
    size_t count = noolith_details_object_count(details);
    printf("objects %zu\n", count);
    for (size_t i = 0; i <= count; ++i)
    {
        NoolithDetailObject o;
        if (!noolith_details_object(details, i, &o))
        {
            printf("%zu: none\n", i);
            continue;
        }
        printf("%zu: %.*s %.*s flags %u scale %.9g..%.9g, %zu vertices %zu indices\n", i, (int)o.shader.size, o.shader.data, (int)o.texture.size, o.texture.data, o.flags, o.min_scale, o.max_scale,
            o.vertex_count, o.index_count);
        const char* key = "levels/test/build_details";
        NoolithStr key_str = {key, strlen(key)};
        NoolithStr nmesh = noolith_details_object_nmesh(details, i, key_str);
        printf("   nmesh %zu %016llx\n", nmesh.size, (unsigned long long)fnv((const unsigned char*)nmesh.data, nmesh.size));
    }
    NoolithStr none = noolith_details_object_nmesh(details, count, data);
    printf("no such nmesh %zu\n", none.size);
    const int32_t* dither = noolith_details_dither(details);
    long sum = 0;
    for (int i = 0; i < 256; ++i)
    {
        sum += dither[i] * (i + 1);
    }
    printf("dither %d %d %d %ld\n", dither[0], dither[1], dither[16], sum);
    int32_t range[4];
    if (!noolith_details_slot_range(details, range))
    {
        printf("no slots\ndone\n");
        noolith_details_free(details);
        return 0;
    }
    printf("slots %d..%d x %d..%d\n", range[0], range[2], range[1], range[3]);
    for (int32_t sy = range[1] - 1; sy <= range[3] + 1; ++sy)
    {
        for (int32_t sx = range[0] - 1; sx <= range[2] + 1; ++sx)
        {
            NoolithDetailSlot s;
            bool has = noolith_details_slot(details, sx, sy, &s);
            bool empty = noolith_details_slot_empty(details, sx, sy);
            float bottom = -1.0f, top = -1.0f;
            noolith_details_slot_height(details, sx, sy, &bottom, &top);
            printf("slot %d %d: %d empty %d height %.9g..%.9g", sx, sy, has, empty, bottom, top);
            if (has)
            {
                printf(" xr %d %d y %.9g %.9g ids %u %u %u %u light %.9g %.9g alpha", s.xr_x, s.xr_z, s.y_base, s.y_height, s.id[0], s.id[1], s.id[2], s.id[3], s.sun, s.hemi);
                for (int p = 0; p < 4; ++p)
                {
                    for (int k = 0; k < 4; ++k)
                    {
                        printf(" %.9g", s.alpha[p][k]);
                    }
                }
            }
            printf("\n");
            const float densities[2] = {0.3f, 1.0f};
            for (int d = 0; d < 2; ++d)
            {
                int calls = 0;
                size_t placed = noolith_details_generate_slot(details, sx, sy, densities[d], d == 0 ? 1.0f : 1.5f, ground, &calls, print_instance, NULL);
                printf(" density %.9g: %zu placed, %d asked\n", densities[d], placed, calls);
            }
        }
    }
    noolith_details_free(details);
    printf("done\n");
    return 0;
}
