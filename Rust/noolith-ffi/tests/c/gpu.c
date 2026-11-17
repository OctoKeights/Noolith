/* The graphics card's particle players through the interface: a scenario of players made,
   commanded, given a region, destroyed, and the frames it flushes, each list hashed.
   tests/c_programs.rs does the same with the data crate directly.
   Usage: gpu <particles.xr> */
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

static uint64_t fnv(const void* data, size_t size)
{
    const unsigned char* b = data;
    uint64_t hash = 14695981039346656037ull;
    for (size_t i = 0; i < size; ++i)
    {
        hash = (hash ^ b[i]) * 1099511628211ull;
    }
    return hash;
}

#define LIST(name, pointer, count, unit) printf(" %s %zu %016llx", name, count, (unsigned long long)fnv(pointer, (count) * (unit)))

static void print_frame(const char* what, bool ran, const NoolithGpuParticleFrame* f)
{
    printf("%s: ran %d frame %llu force %d tables %d", what, ran, (unsigned long long)f->frame, f->force_render, f->has_tables);
    LIST("defs", f->defs, f->def_count, 4);
    LIST("actions", f->actions, f->action_count, 16);
    LIST("perm", f->noise_perm, f->noise_perm_count, 4);
    LIST("grad", f->noise_grad, f->noise_grad_count, 16);
    printf(" regions %d", f->has_regions);
    LIST("regions", f->regions, f->region_count, 4);
    LIST("cells", f->cells, f->cell_count, 8);
    LIST("cell_tris", f->cell_tris, f->cell_tri_count, 4);
    LIST("tris", f->tris, f->tri_count, 16);
    printf("\n ");
    LIST("players", f->players, f->player_count, 4);
    LIST("effects", f->effects, f->effect_count, 4);
    LIST("children", f->children, f->child_count, 4);
    LIST("commands", f->commands, f->command_count, 16);
    LIST("writes", f->writes, f->write_count, 16);
    printf("\n sizes %u %u %u %u %u %u\n", f->emitters, f->action_states, f->slots, f->player_records, f->items, f->pools);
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
    NoolithParticleLibrary* library = noolith_particles_load(data);
    free(bytes);
    NoolithGpuParticles* gpu = noolith_gpu_particles_new();
    NoolithGpuParticlePlayer none;
    printf("no library: %d\n", noolith_gpu_particles_create_player(gpu, data, 1, &none));
    noolith_gpu_particles_set_library(gpu, library);
    noolith_gpu_particles_set_library(gpu, library);
    NoolithGpuParticleFrame frame;
    bool ran = noolith_gpu_particles_flush(gpu, false, &frame);
    print_frame("tables", ran, &frame);

    /* Three effects and two groups. */
    char names[5][512];
    size_t name_sizes[5] = {0};
    const size_t effects[3] = {5, 40, 300};
    for (int i = 0; i < 3; ++i)
    {
        NoolithParticleEffectDef d;
        if (noolith_particles_effect(library, effects[i], &d))
        {
            name_sizes[i] = d.name.size < 512 ? d.name.size : 512;
            memcpy(names[i], d.name.data, name_sizes[i]);
        }
    }
    for (int i = 0; i < 2; ++i)
    {
        NoolithStr g = {NULL, 0};
        if (noolith_particles_group(library, (size_t)(3 + 50 * i), &g, NULL))
        {
            name_sizes[3 + i] = g.size < 512 ? g.size : 512;
            memcpy(names[3 + i], g.data, name_sizes[3 + i]);
        }
    }
    uint32_t players[5];
    for (int i = 0; i < 5; ++i)
    {
        NoolithStr name = {names[i], name_sizes[i]};
        NoolithGpuParticlePlayer p;
        players[i] = NOOLITH_GPU_NONE;
        if (!noolith_gpu_particles_create_player(gpu, name, 100u + (uint32_t)i, &p))
        {
            printf("%.*s: none\n", (int)name.size, name.data);
            continue;
        }
        players[i] = p.player;
        printf("%.*s: player %u emitters %u+%u main %u slots %u+%u collides %d batches %zu:", (int)name.size, name.data, p.player, p.emitter_first, p.emitter_count, p.main_emitters,
            p.slot_first, p.slot_count, p.collides, p.batch_count);
        for (size_t b = 0; b < p.batch_count; ++b)
        {
            printf(" (%u %u %u %u %u)", p.batches[b].def, p.batches[b].slot_first, p.batches[b].slots, p.batches[b].item, p.batches[b].kind);
        }
        printf(" created %llu\n", (unsigned long long)noolith_gpu_particles_created_frame(gpu, p.player));
    }
    NoolithStr missing = {"no such effect", 14};
    printf("missing: %d\n", noolith_gpu_particles_create_player(gpu, missing, 1, &none));

    const float floor[18] = {-20, -1, -20, -20, -1, 20, 20, -1, 20, -20, -1, -20, 20, -1, 20, 20, -1, -20};
    NoolithParticleRegion region = {-20.0f, -20.0f, 2.0f, 20, 20, floor, 2};
    float m[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 0.5f, -2, 1};
    const float velocity[3] = {1, 2, 3};
    for (int i = 0; i < 5; ++i)
    {
        if (players[i] != NOOLITH_GPU_NONE)
        {
            noolith_gpu_particles_command(gpu, players[i], NOOLITH_GPU_CMD_UPDATE_PARENT | NOOLITH_GPU_CMD_PLAY | NOOLITH_GPU_CMD_ON_FRAME, 33, m, velocity);
        }
    }
    noolith_gpu_particles_set_region(gpu, players[1], &region);
    noolith_gpu_particles_set_region(gpu, players[3], &region);
    ran = noolith_gpu_particles_flush(gpu, false, &frame);
    print_frame("first", ran, &frame);

    /* A frame for the first, a deferred stop for the third, the second destroyed. */
    noolith_gpu_particles_command(gpu, players[0], NOOLITH_GPU_CMD_ON_FRAME, 16, NULL, NULL);
    noolith_gpu_particles_command(gpu, players[2], NOOLITH_GPU_CMD_STOP | NOOLITH_GPU_CMD_STOP_DEFERRED, 0, NULL, NULL);
    noolith_gpu_particles_command(gpu, players[2], NOOLITH_GPU_CMD_ON_FRAME, 20, NULL, NULL);
    noolith_gpu_particles_destroy_player(gpu, players[1]);
    noolith_gpu_particles_set_region(gpu, players[3], NULL);
    ran = noolith_gpu_particles_flush(gpu, false, &frame);
    print_frame("second", ran, &frame);
    printf("destroyed created %llu, slots %u\n", (unsigned long long)noolith_gpu_particles_created_frame(gpu, players[1]), noolith_gpu_particles_slot_count(gpu));

    /* A new player in the freed ranges, then everything drawn. */
    NoolithStr again = {names[1], name_sizes[1]};
    NoolithGpuParticlePlayer p;
    if (noolith_gpu_particles_create_player(gpu, again, 9, &p))
    {
        printf("again: player %u emitters %u slots %u\n", p.player, p.emitter_first, p.slot_first);
    }
    ran = noolith_gpu_particles_flush(gpu, true, &frame);
    print_frame("forced", ran, &frame);
    ran = noolith_gpu_particles_flush(gpu, false, &frame);
    print_frame("nothing", ran, &frame);
    noolith_gpu_particles_free(gpu);
    noolith_particles_free(library);
    printf("done\n");
    return 0;
}
