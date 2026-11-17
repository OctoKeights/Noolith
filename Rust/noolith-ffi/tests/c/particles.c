/* Particle effects on the CPU through the interface: a library's effects and groups, and some
   of them played two seconds while moving, over a floor for those that collide, stopped
   deferred halfway, their sprites hashed. tests/c_programs.rs does the same with the data
   crate directly. Usage: particles <particles.xr> */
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

typedef struct Sprites
{
    uint64_t hash;
    size_t count;
} Sprites;

static void hash_bytes(Sprites* s, const void* data, size_t size)
{
    const unsigned char* b = data;
    for (size_t i = 0; i < size; ++i)
    {
        s->hash = (s->hash ^ b[i]) * 1099511628211ull;
    }
}

static void each_sprite(void* user, size_t effect, const NoolithParticleSprite* p)
{
    Sprites* s = user;
    ++s->count;
    uint32_t e = (uint32_t)effect;
    int32_t mode = p->mode;
    hash_bytes(s, &e, 4);
    hash_bytes(s, &mode, 4);
    hash_bytes(s, p->position, 12);
    hash_bytes(s, p->direction, 12);
    hash_bytes(s, p->t, 12);
    hash_bytes(s, p->r, 12);
    hash_bytes(s, &p->rx, 4);
    hash_bytes(s, &p->ry, 4);
    hash_bytes(s, &p->sina, 4);
    hash_bytes(s, &p->cosa, 4);
    hash_bytes(s, p->uv, 16);
    hash_bytes(s, p->color, 16);
}

static void play(const NoolithParticleLibrary* library, NoolithStr name)
{
    printf("%.*s: exists %d looped %d collides %d", (int)name.size, name.data, noolith_particles_exists(library, name), noolith_particles_looped(library, name),
        noolith_particles_collides(library, name));
    NoolithParticlePlayer* player = noolith_particle_player_new(library, name, 7);
    if (!player)
    {
        printf(" no player\n");
        return;
    }
    if (noolith_particles_collides(library, name))
    {
        /* A floor a metre below, 40 m across. */
        const float floor[18] = {-20, -1, -20, -20, -1, 20, 20, -1, 20, -20, -1, -20, 20, -1, 20, 20, -1, -20};
        NoolithParticleRegion region = {-20.0f, -20.0f, 2.0f, 20, 20, floor, 2};
        noolith_particle_player_set_region(player, &region);
    }
    float m[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    noolith_particle_player_update_parent(player, m, NULL);
    noolith_particle_player_play(player);
    printf("\n");
    for (int f = 0; f < 60; ++f)
    {
        m[12] = 0.05f * (float)f;
        const float velocity[3] = {1.5f, 0.0f, 0.0f};
        noolith_particle_player_update_parent(player, m, velocity);
        if (f == 30)
        {
            noolith_particle_player_stop(player, true);
        }
        noolith_particle_player_on_frame(player, 33);
        if (f % 10 == 9)
        {
            Sprites s = {14695981039346656037ull, 0};
            size_t count = noolith_particle_player_each_sprite(player, each_sprite, &s);
            printf("  %d: playing %d, %zu sprites (%zu) %016llx\n", f, noolith_particle_player_is_playing(player), count, s.count, (unsigned long long)s.hash);
        }
    }
    noolith_particle_player_free(player);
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
    size_t effects = noolith_particles_effect_count(library);
    size_t groups = noolith_particles_group_count(library);
    printf("effects %zu groups %zu\n", effects, groups);
    for (size_t i = 0; i <= effects; ++i)
    {
        NoolithParticleEffectDef d;
        if (!noolith_particles_effect(library, i, &d))
        {
            printf("%zu: none\n", i);
            continue;
        }
        printf("%zu: %.*s [%.*s] [%.*s] %08x %u %.9g found %d\n", i, (int)d.name.size, d.name.data, (int)d.shader.size, d.shader.data, (int)d.texture.size, d.texture.data, d.flags,
            d.max_particles, d.time_limit, noolith_particles_find_effect(library, d.name));
    }
    char name[512];
    for (size_t i = 0; i < effects; i += 37)
    {
        NoolithParticleEffectDef d;
        noolith_particles_effect(library, i, &d);
        size_t n = d.name.size < sizeof name ? d.name.size : sizeof name;
        memcpy(name, d.name.data, n);
        NoolithStr copy = {name, n};
        play(library, copy);
    }
    for (size_t i = 0; i < groups; i += 11)
    {
        NoolithStr g;
        float limit = 0.0f;
        noolith_particles_group(library, i, &g, &limit);
        size_t n = g.size < sizeof name ? g.size : sizeof name;
        memcpy(name, g.data, n);
        NoolithStr copy = {name, n};
        printf("group %zu limit %.9g ", i, limit);
        play(library, copy);
    }
    NoolithStr none = {"no such effect", 14};
    play(library, none);
    noolith_particles_free(library);
    printf("done\n");
    return 0;
}
