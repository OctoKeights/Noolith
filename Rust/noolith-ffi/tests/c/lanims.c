/* Light animations through the interface, printed as noolith-parity's lanims dump prints them
   (tests/c_programs.rs does the same with the data crate directly).
   Usage: lanims <lanims.xr> */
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

static unsigned bits(float value)
{
    unsigned out;
    memcpy(&out, &value, 4);
    return out;
}

static void print_key(void* user, int32_t frame, uint32_t color)
{
    (void)user;
    printf(" %d %08x\n", frame, color);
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
    NoolithLightAnimations* library = noolith_light_animations_load(data);
    free(bytes);
    if (!library)
    {
        printf("not light animations\n");
        return 0;
    }
    size_t count = noolith_light_animations_count(library);
    printf("items %zu\n", count);
    for (size_t i = 0; i < count; ++i)
    {
        NoolithLightAnimation item;
        noolith_light_animations_get(library, i, &item);
        printf("%.*s %08x %d %zu\n", (int)item.name.size, item.name.data, bits(item.fps), item.frame_count, item.key_count);
        noolith_light_animations_each_key(library, i, print_key, NULL);
        printf(" at");
        for (int step = -2; step < 40; ++step)
        {
            printf(" %08x", noolith_light_animations_calculate(library, i, (float)step * 0.37f));
        }
        float rgba[4];
        noolith_light_animations_color(library, i, 1.5f, rgba);
        printf("\n color %08x %08x %08x %08x\n", bits(rgba[0]), bits(rgba[1]), bits(rgba[2]), bits(rgba[3]));
    }
    /* Finding them again by name, in upper case. */
    for (size_t i = 0; i < count; ++i)
    {
        NoolithLightAnimation item;
        noolith_light_animations_get(library, i, &item);
        char name[256];
        size_t length = item.name.size < sizeof name - 1 ? item.name.size : sizeof name - 1;
        for (size_t k = 0; k < length; ++k)
        {
            char c = item.name.data[k];
            name[k] = c >= 'a' && c <= 'z' ? (char)(c - 32) : c;
        }
        NoolithStr upper = {name, length};
        int32_t found = noolith_light_animations_index_of(library, upper);
        if (found < 0 || (size_t)found > i)
        {
            printf("%zu not found by name (%d)\n", i, found);
        }
    }
    NoolithStr none = {"no such animation", 17};
    float rgba[4];
    bool colored = noolith_light_animations_color(library, count, 0.0f, rgba);
    printf("none %d, out of range %08x %d %.9g\n", noolith_light_animations_index_of(library, none), noolith_light_animations_calculate(library, count, 1.0f), colored, rgba[0]);
    noolith_light_animations_free(library);
    return 0;
}
