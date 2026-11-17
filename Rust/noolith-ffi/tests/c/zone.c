/* The zones of a level through the interface: each level.spawn object that is one, what it
   is, and forty frames of two of each kind with made-up objects coming near, a bullet through it, switched
   off and on, and its lights. tests/c_programs.rs does the same with the data crate directly.
   Usage: zone <system.ltx> <level.spawn> */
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

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

#define S(s) (int)(s).size, (s).data

static void print3(const float* v)
{
    printf(" %.9g %.9g %.9g", v[0], v[1], v[2]);
}

static void print_frame(const NoolithZoneFrame* f)
{
    for (size_t i = 0; i < f->hit_count; ++i)
    {
        const NoolithHit* h = &f->hits[i].hit;
        printf("  hit %u: kind %d power %.9g impulse %.9g ap %.9g bone [%.*s] who %u", f->hits[i].id, h->kind, h->power, h->impulse, h->armor_piercing, S(h->bone), h->who);
        print3(h->direction);
        printf("\n");
    }
    for (size_t i = 0; i < f->pull_count; ++i)
    {
        printf("  pull %u: %.9g %.9g", f->pulls[i].id, f->pulls[i].velocity, f->pulls[i].impulse);
        print3(f->pulls[i].direction);
        printf("\n");
    }
    for (size_t i = 0; i < f->lift_count; ++i)
    {
        const NoolithZoneLift* l = &f->lifts[i];
        printf("  lift %d %u: %.9g %u %.9g", l->kind, l->id, l->strength, l->time, l->impulse);
        print3(l->target);
        print3(l->direction);
        printf("\n");
    }
    for (size_t i = 0; i < f->effect_count; ++i)
    {
        printf("  effect [%.*s] [%.*s] on %u at", S(f->effects[i].particles), S(f->effects[i].sound), f->effects[i].object);
        print3(f->effects[i].position);
        printf("\n");
    }
    for (size_t i = 0; i < f->object_particle_count; ++i)
    {
        printf("  object particles %u [%.*s] %d\n", f->object_particles[i].id, S(f->object_particles[i].particles), f->object_particles[i].start);
    }
    for (size_t i = 0; i < f->artefact_count; ++i)
    {
        const NoolithZoneArtefact* a = &f->artefacts[i];
        printf("  artefact [%.*s] %.9g [%.*s] [%.*s]", S(a->section), a->impulse, S(a->particles), S(a->sound));
        print3(a->position);
        print3(a->direction);
        printf("\n");
    }
    for (size_t i = 0; i < f->gravity_count; ++i)
    {
        printf("  gravity %u %d\n", f->gravity[i].id, f->gravity[i].on);
    }
    for (size_t i = 0; i < f->speed_limit_count; ++i)
    {
        printf("  speed limit %u %.9g\n", f->speed_limits[i].id, f->speed_limits[i].speed);
    }
    for (size_t i = 0; i < f->entered_count; ++i)
    {
        printf("  entered %u\n", f->entered[i]);
    }
    for (size_t i = 0; i < f->left_count; ++i)
    {
        printf("  left %u\n", f->left[i]);
    }
    printf("  animation [%.*s] idle changed %d wind %.9g stopped %d light %d state %d\n", S(f->animation), f->idle_changed, f->wind, f->wind_stopped, f->blowout_light_started, f->state_changed);
}

static void print_info(const NoolithZone* zone)
{
    NoolithZoneInfo z;
    noolith_zone_info(zone, &z);
    printf(" kind %d state %d enabled %d on %d radius %.9g power %.9g time %.9g at", z.kind, z.state, z.enabled, z.is_on, z.radius, z.max_power, z.time);
    print3(z.position);
    print3(z.centre);
    printf(" visual [%.*s] [%.*s] [%.*s] idle [%.*s] [%.*s] off [%.*s] [%.*s] light [%.*s] %.9g\n", S(z.visual), S(z.startup_animation), S(z.attack_animation), S(z.idle_particles), S(z.idle_sound),
        S(z.disabled_particles), S(z.disabled_sound), S(z.idle_light_animation), z.light_height);
}

int main(int argc, char** argv)
{
    if (argc < 3)
    {
        return 2;
    }
    noolith_seed_random(7);
    /* A class that isn't an anomaly's has no zone kind; the zones' own are checked below. */
    if (noolith_zone_kind_of_class(str("O_PHYS_S")) != -1 || noolith_zone_kind_of_class(str("zs_mbald")) != NOOLITH_ZONE_KIND_MOSQUITO_BALD)
    {
        return 3;
    }
    NoolithIni* system = noolith_ini_open_disk(str(argv[1]));
    size_t size = 0;
    unsigned char* bytes = read_file(argv[2], &size);
    NoolithStr data = {(const char*)bytes, size};
    NoolithLevelSpawn* spawn = noolith_level_spawn_read(data);
    free(bytes);
    size_t count = noolith_level_spawn_count(spawn);
    int zones = 0;
    int of_kind[9] = {0};
    for (size_t i = 0; i < count && zones < 12; ++i)
    {
        NoolithSpawnObject o;
        noolith_level_spawn_get(spawn, i, &o);
        /* X-Ray's position from the Unreal one (cm: X = z, Y = x, Z = y). */
        const float position[3] = {o.position[1] / 100.0f, o.position[2] / 100.0f, o.position[0] / 100.0f};
        char section[256];
        size_t length = o.section.size < sizeof section - 1 ? o.section.size : sizeof section - 1;
        memcpy(section, o.section.data, length);
        section[length] = 0;
        NoolithZone* zone = noolith_zone_new(system, o.section, o.state, o.version, position, o.angles);
        if (!zone)
        {
            continue;
        }
        NoolithZoneInfo kind;
        noolith_zone_info(zone, &kind);
        /* Two of each kind at most, for more kinds. */
        if (kind.kind < 0 || kind.kind > 8 || of_kind[kind.kind]++ >= 2)
        {
            noolith_zone_free(zone);
            continue;
        }
        NoolithStr class_name;
        if (!noolith_ini_read_string(system, str(section), str("class"), &class_name) || noolith_zone_kind_of_class(class_name) != kind.kind)
        {
            printf("zone %s: its class gives another kind\n", section);
        }
        ++zones;
        printf("zone %s:", section);
        print_info(zone);
        NoolithZoneInfo info;
        noolith_zone_info(zone, &info);
        const float* c = info.centre;
        const float camera[3] = {c[0] + 4.0f, c[1] + 1.5f, c[2]};
        NoolithZoneFrame frame;
        for (int f = 0; f < 40; ++f)
        {
            NoolithZoneObject objects[3];
            memset(objects, 0, sizeof objects);
            size_t n = 0;
            NoolithZoneObject* actor = &objects[n++];
            actor->id = 0;
            actor->position[0] = c[0] + 3.0f - 0.1f * (float)f;
            actor->position[1] = c[1];
            actor->position[2] = c[2];
            memcpy(actor->centre, actor->position, sizeof actor->centre);
            actor->radius = 0.9f;
            actor->mass = 80.0f;
            actor->speed = 1.0f;
            actor->creature = actor->alive = actor->actor = true;
            NoolithZoneObject* body = &objects[n++];
            body->id = 77;
            body->position[0] = c[0] + 0.5f;
            body->position[1] = c[1];
            body->position[2] = c[2] + 0.5f;
            memcpy(body->centre, body->position, sizeof body->centre);
            body->radius = 0.4f;
            body->mass = 20.0f;
            body->physics = true;
            if (f >= 10 && f < 15)
            {
                NoolithZoneObject* bolt = &objects[n++];
                bolt->id = 50;
                memcpy(bolt->position, c, sizeof bolt->position);
                memcpy(bolt->centre, c, sizeof bolt->centre);
                bolt->radius = 0.05f;
                bolt->mass = 0.1f;
                bolt->speed = 4.0f;
                bolt->bolt = bolt->physics = true;
            }
            noolith_zone_update(zone, 0.1f, objects, n, camera, &frame);
            printf(" frame %d:\n", f);
            print_frame(&frame);
            if (f % 10 == 9)
            {
                float color[3] = {0, 0, 0}, range = 0.0f, height = 0.0f;
                bool blowout = noolith_zone_blowout_light(zone, color, &range);
                printf("  blowout light %d %.9g", blowout, range);
                print3(color);
                bool idle = noolith_zone_idle_light(zone, &range, &height);
                printf(" idle light %d %.9g %.9g effector %.9g fade %.9g\n", idle, range, height, noolith_zone_effector_factor(zone, camera, 0.25f), noolith_zone_campfire_fade(zone));
            }
        }
        noolith_zone_bullet_hit(zone, c, &frame);
        printf(" bullet:\n");
        print_frame(&frame);
        noolith_zone_turn(zone, false, &frame);
        printf(" off:\n");
        print_frame(&frame);
        noolith_zone_turn(zone, true, &frame);
        printf(" on:\n");
        print_frame(&frame);
        printf(" after:");
        print_info(zone);
        noolith_zone_free(zone);
    }
    printf("zones %d\n", zones);
    noolith_level_spawn_free(spawn);
    noolith_ini_free(system);
    printf("done\n");
    return 0;
}
