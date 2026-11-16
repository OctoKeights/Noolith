/*
 * The game materials, a bullet and a person's condition through the C interface:
 *
 *   combat <system.ltx> <gamemtl.xr>
 *
 * A made-up shot flies five frames, meets earth, then a stalker's spine; what each step gives
 * is printed, and the tests hold it to the Rust's own answers (tests/c_programs.rs).
 */
#include "noolith.h"

#include <stdio.h>
#include <string.h>

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

#define P(s) (int)(s).size, (s).data

static void each_name(void* user, NoolithStr name)
{
    int* first = (int*)user;
    if (*first)
    {
        printf(" first %.*s", P(name));
        *first = 0;
    }
}

static void impact(const char* what, const NoolithImpact* i)
{
    printf("%s: power %.6g impulse %.6g stopped %d ricochet %d pierced %d passed %d\n", what, i->power, i->impulse, i->stopped, i->ricochet, i->pierced, i->passed);
}

int main(int argc, char** argv)
{
    if (argc != 3)
        return 2;
    noolith_seed_random(7);
    NoolithIni* system = noolith_ini_open_disk(str(argv[1]));
    NoolithMaterials* materials = noolith_materials_open(str(argv[2]));
    if (!materials)
    {
        printf("no materials: %.*s\n", P(noolith_last_error()));
        return 1;
    }
    printf("materials %zu pairs %zu\n", noolith_materials_count(materials), noolith_materials_pair_count(materials));
    const char* names[] = {"materials\\earth", "creatures\\human", "OBJECTS\\BULLET", "no such"};
    for (int i = 0; i < 4; ++i)
    {
        int32_t index = noolith_materials_index_of(materials, str(names[i]));
        printf("%s: %d", names[i], index);
        NoolithMaterial m;
        if (index >= 0 && noolith_materials_get(materials, (size_t)index, &m))
            printf(" id %u name %.*s flags %08x shoot %.6g density %.6g flotation %.6g", m.id, P(m.name), m.flags, m.shoot_factor, m.density_factor, m.flotation);
        printf("\n");
    }
    int32_t bullet_material = noolith_materials_index_of(materials, str("objects\\bullet"));
    int32_t earth = noolith_materials_index_of(materials, str("materials\\earth"));
    for (int kind = NOOLITH_PAIR_STEP_SOUNDS; kind <= NOOLITH_PAIR_COLLIDE_MARKS; ++kind)
    {
        int first = 1;
        printf("pair list %d:", kind);
        int32_t n = noolith_materials_pair_list(materials, bullet_material, earth, kind, each_name, &first);
        printf(" (%d)\n", n);
    }
    uint32_t id0 = 0, id1 = 0;
    noolith_materials_pair_at(materials, 0, &id0, &id1);
    printf("pair 0: %u %u, id %u at %d\n", id0, id1, id1, noolith_materials_index_of_id(materials, id1));

    NoolithShot shot;
    memset(&shot, 0, sizeof shot);
    shot.origin[1] = 1.0f;
    shot.direction[2] = 1.0f;
    shot.speed = 400.0f;
    shot.power = 0.5f;
    shot.impulse = 100.0f;
    shot.max_distance = 300.0f;
    shot.armor_piercing = 0.1f;
    shot.pierce = 1.0f;
    shot.air_resistance = 0.03f;
    shot.kind = NOOLITH_HIT_FIRE_WOUND;
    shot.who = 0;
    shot.weapon = 0xFFFF;
    NoolithBallistics b = {9.81f, 1.0f, 3.0f, 0.8f, 2.0f, 50.0f, 0.01f, 225.0f, 0.0f, 1.0f, false};
    NoolithBullet* bullet = noolith_bullet_new(&shot, &b);
    for (int f = 0; f < 5; ++f)
    {
        float from[3], to[3];
        bool flying = noolith_bullet_advance(bullet, 1.0f / 60.0f, from, to);
        printf("frame %d: %d from %.6g %.6g %.6g to %.6g %.6g %.6g\n", f, flying, from[0], from[1], from[2], to[0], to[1], to[2]);
    }
    const float point[3] = {0.0f, 0.95f, 10.0f}, normal[3] = {0.0f, 0.0f, -1.0f};
    NoolithImpact earth_impact;
    noolith_bullet_hit_surface(bullet, point, normal, materials, earth, &earth_impact);
    impact("earth", &earth_impact);
    bool hits = noolith_bullet_hits_actor(bullet, 0.5f, 0.5f, 1.0f, 20.0f);
    printf("hits actor %d, done %d\n", hits, noolith_bullet_done(bullet));

    NoolithBullet* second = noolith_bullet_new(&shot, &b);
    NoolithImpact body;
    noolith_bullet_hit_surface(second, point, normal, materials, noolith_materials_index_of(materials, str("creatures\\human")), &body);
    impact("body", &body);
    NoolithHit hit;
    noolith_bullet_make_hit(second, &body, str("bip01_spine"), &hit);
    printf("hit kind %d power %.6g impulse %.6g ap %.6g bone %.*s who %u aim %d wound %d\n", hit.kind, hit.power, hit.impulse, hit.armor_piercing, P(hit.bone), hit.who, hit.aim_bullet, hit.add_wound);

    NoolithCreature* stalker = noolith_creature_new(system, str("Stalker"));
    NoolithStr body_material = noolith_creature_body_material(stalker);
    printf("stalker %d body %.*s health %.6g alive %d\n", stalker != NULL, P(body_material), noolith_creature_health(stalker), noolith_creature_alive(stalker));
    bool killed = noolith_creature_hit(stalker, &hit);
    printf("hit: killed %d health %.6g last hitter %u\n", killed, noolith_creature_health(stalker), noolith_creature_last_hitter(stalker));
    killed = noolith_creature_update(stalker, 10.0f);
    printf("10 s on: killed %d health %.6g\n", killed, noolith_creature_health(stalker));
    noolith_creature_set_dead(stalker);
    bool alive = noolith_creature_alive(stalker);
    printf("set dead: alive %d, hit then %d\n", alive, noolith_creature_hit(stalker, &hit));
    printf("no section %d\n", noolith_creature_new(system, str("no_such_section")) != NULL);
    int32_t r0 = noolith_random_int(10), r1, r2;
    r1 = noolith_random_int(10);
    r2 = noolith_random_int(1);
    printf("random %d %d %d\n", r0, r1, r2);

    noolith_creature_free(stalker);
    noolith_bullet_free(bullet);
    noolith_bullet_free(second);
    noolith_materials_free(materials);
    noolith_ini_free(system);
    return 0;
}
