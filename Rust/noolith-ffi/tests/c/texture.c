/* .ntex textures decoded through the interface: each file's size, use and a hash of its
   pixels, or why it doesn't decode. Usage: texture <file.ntex>... */
#include "noolith.h"

#include <stdio.h>
#include <stdlib.h>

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

int main(int argc, char** argv)
{
    for (int i = 1; i < argc; ++i)
    {
        size_t size = 0;
        unsigned char* bytes = read_file(argv[i], &size);
        NoolithStr ntex = {(const char*)bytes, size};
        NoolithTexture* texture = noolith_texture_decode_ntex(ntex);
        free(bytes);
        if (!texture)
        {
            NoolithStr error = noolith_last_error();
            printf("error: %.*s\n", (int)error.size, error.data);
            continue;
        }
        NoolithTextureInfo info;
        noolith_texture_info(texture, &info);
        size_t count = 0;
        const uint8_t* pixels = noolith_texture_bgra(texture, &count);
        uint64_t hash = 14695981039346656037ull;
        for (size_t k = 0; k < count; ++k)
        {
            hash = (hash ^ pixels[k]) * 1099511628211ull;
        }
        printf("%u x %u role %d srgb %d alpha %d, %zu bytes %016llx\n", info.width, info.height, info.role, info.srgb, info.has_alpha, count, (unsigned long long)hash);
        noolith_texture_free(texture);
    }
    printf("done\n");
    return 0;
}
