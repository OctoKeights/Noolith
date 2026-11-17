/* The game graph through the interface: its levels and every vertex.
   Usage: game_graph <game.graph> */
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

static void print_level(void* user, const NoolithGameLevel* level)
{
    (void)user;
    printf("level %u %.*s %.*s at %.9g %.9g %.9g\n", level->id, (int)level->name.size, level->name.data, (int)level->section.size, level->section.data,
        level->offset[0], level->offset[1], level->offset[2]);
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
    NoolithGameGraph* graph = noolith_game_graph_read(data);
    free(bytes);
    if (!graph)
    {
        NoolithStr error = noolith_last_error();
        printf("error: %.*s\ndone\n", (int)error.size, error.data);
        return 0;
    }
    uint32_t count = noolith_game_graph_vertex_count(graph);
    printf("version %u vertices %u\n", noolith_game_graph_version(graph), count);
    noolith_game_graph_each_level(graph, print_level, NULL);
    for (uint32_t i = 0; i <= count; ++i)
    {
        NoolithGameVertex v;
        if (!noolith_game_graph_vertex(graph, i, &v))
        {
            printf("%u: none\n", i);
            continue;
        }
        printf("%u: %.9g %.9g %.9g / %.9g %.9g %.9g level %u vertex %u types %u %u %u %u edges %u deaths %u\n", i, v.level_point[0], v.level_point[1], v.level_point[2],
            v.game_point[0], v.game_point[1], v.game_point[2], v.level_id, v.level_vertex_id, v.vertex_types[0], v.vertex_types[1], v.vertex_types[2],
            v.vertex_types[3], v.edge_count, v.death_point_count);
    }
    noolith_game_graph_free(graph);
    printf("done\n");
    return 0;
}
