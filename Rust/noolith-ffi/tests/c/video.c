/* A video through the interface: its sizes, then a hash of the surface at times through it,
   looped and held, with and without an alpha video. tests/c_programs.rs does the same with
   the data crate directly. Usage: video <file.ogm> [<alpha.ogm>] */
#include "noolith.h"

#include <stdio.h>
#include <stdlib.h>

static unsigned char* read_file(const char* path, size_t* size)
{
    FILE* file = fopen(path, "rb");
    if (!file)
    {
        *size = 0;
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

static void print_error(const char* what)
{
    NoolithStr error = noolith_last_error();
    printf("%s: %.*s\n", what, (int)error.size, error.data);
}

/* FNV-1a over the surface. */
static void print_surface(const NoolithVideo* video)
{
    size_t size = 0;
    const uint8_t* pixels = noolith_video_bgra(video, &size);
    uint64_t hash = 14695981039346656037ull;
    for (size_t i = 0; i < size; ++i)
    {
        hash = (hash ^ pixels[i]) * 1099511628211ull;
    }
    printf(" %zu %016llx\n", size, (unsigned long long)hash);
}

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        return 2;
    }
    size_t size = 0;
    unsigned char* bytes = read_file(argv[1], &size);
    NoolithStr whole = {(const char*)bytes, size};
    NoolithVideo* video = noolith_video_open(whole);
    if (!video)
    {
        print_error("not a video");
        /* Cut short, it may still open. */
        NoolithStr cut = {(const char*)bytes, size / 3};
        video = noolith_video_open(cut);
        if (!video)
        {
            print_error("cut short");
            free(bytes);
            return 0;
        }
        printf("cut short opens\n");
    }
    if (argc > 2)
    {
        size_t alpha_size = 0;
        unsigned char* alpha = read_file(argv[2], &alpha_size);
        NoolithStr alpha_bytes = {(const char*)alpha, alpha_size};
        bool opened = noolith_video_open_alpha(video, alpha_bytes);
        printf("alpha %d\n", opened);
        if (!opened)
        {
            print_error("alpha");
        }
        free(alpha);
    }
    int32_t width = noolith_video_width(video);
    int32_t height = noolith_video_height(video);
    int32_t surface_width = noolith_video_surface_width(video);
    int32_t surface_height = noolith_video_surface_height(video);
    double fps = noolith_video_fps(video);
    uint32_t duration = noolith_video_duration_ms(video);
    printf("%d x %d on %d x %d, %.6f fps, %u ms\n", width, height, surface_width, surface_height, fps, duration);
    printf("first:");
    print_surface(video);
    for (int looped = 1; looped >= 0; --looped)
    {
        for (uint32_t step = 0; step < 12; ++step)
        {
            uint32_t t = step * (duration / 5 + 37);
            bool changed = noolith_video_update(video, t, looped);
            printf("%s %u: %d", looped ? "looped" : "held", t, changed);
            print_surface(video);
        }
    }
    noolith_video_free(video);
    free(bytes);
    printf("done\n");
    return 0;
}
