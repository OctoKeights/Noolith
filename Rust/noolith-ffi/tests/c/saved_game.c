/* Saved games through the interface: one written, read back, the extensions, the newest in a
   folder, and a file that isn't one. Usage: saved_game <folder> */
#include "noolith.h"

#include <stdio.h>
#include <string.h>

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

static void print_str(const char* name, NoolithStr text)
{
    printf("%s \"%.*s\" (%zu)\n", name, (int)text.size, text.data, text.size);
}

static void print_name(void* user, NoolithStr text)
{
    printf("%s: %.*s\n", (const char*)user, (int)text.size, text.data);
}

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        return 2;
    }
    char path[4096];
    NoolithSavedGame save;
    noolith_saved_game_init(&save);
    printf("defaults: version %d time of day %.17g difficulty %d health %.17g game time %llu level %zu actor %zu\n",
        save.version, save.time_of_day, save.difficulty, save.actor_health, (unsigned long long)save.game_time, save.level.size, save.actor.size);
    save.game = str("cop_original");
    save.level = str("zaton");
    save.position[0] = 1234.5;
    save.position[1] = -0.1;
    save.position[2] = 1e-7;
    save.yaw = 359.99;
    save.pitch = -12.25;
    save.game_time = 63428985600000ull;
    save.time_of_day = 45296.75;
    save.weather = str("w\xe0rm \"rain\"\\");
    save.difficulty = 3;
    save.actor_health = 0.4321;
    save.real_time = str("2026-11-17 10:11:12");
    save.actor = str("{\"money\": 5000, \"items\": [\"wpn_pm\"]}");
    save.world = str("{\"taken\": []}");
    snprintf(path, sizeof path, "%s/zaton_1.scop", argv[1]);
    bool written = noolith_saved_game_write(str(path), &save);
    printf("written %d\n", written);

    NoolithSavedGame back;
    NoolithSavedGameText* text = noolith_saved_game_read(str(path), &back);
    printf("read %d\n", text != NULL);
    if (text)
    {
        printf("version %d position %.17g %.17g %.17g yaw %.17g pitch %.17g game time %llu time of day %.17g difficulty %d health %.17g\n",
            back.version, back.position[0], back.position[1], back.position[2], back.yaw, back.pitch,
            (unsigned long long)back.game_time, back.time_of_day, back.difficulty, back.actor_health);
        print_str("game", back.game);
        print_str("level", back.level);
        print_str("weather", back.weather);
        print_str("real time", back.real_time);
        print_str("actor", back.actor);
        print_str("world", back.world);
        noolith_saved_game_text_free(text);
    }

    /* No actor or world, a second save. */
    save.actor.size = 0;
    save.world.size = 0;
    save.level = str("jupiter");
    snprintf(path, sizeof path, "%s/aaa_2.scop", argv[1]);
    printf("second written %d\n", noolith_saved_game_write(str(path), &save));
    text = noolith_saved_game_read(str(path), &back);
    printf("second read %d\n", text != NULL);
    if (text)
    {
        print_str("level", back.level);
        print_str("actor", back.actor);
        noolith_saved_game_text_free(text);
    }

    const char* games[] = {"cop_original", "anomaly", "soc_original", "cs_original", ""};
    for (int i = 0; i < 5; ++i)
    {
        NoolithStr extension = noolith_saved_game_extension(str(games[i]));
        printf("extension of \"%s\": %.*s\n", games[i], (int)extension.size, extension.data);
    }
    bool found = noolith_saved_game_last(str(argv[1]), str(".scop"), print_name, (void*)"last .scop");
    printf("found %d\n", found);
    found = noolith_saved_game_last(str(argv[1]), str(".sav"), print_name, (void*)"last .sav");
    printf("found %d\n", found);

    snprintf(path, sizeof path, "%s/not_a_save.scop", argv[1]);
    FILE* file = fopen(path, "wb");
    fputs("{\"noolithSave\": 2}", file);
    fclose(file);
    text = noolith_saved_game_read(str(path), &back);
    NoolithStr error = noolith_last_error();
    printf("not a save: %d, why given %d\n", text != NULL, error.size > 0);
    snprintf(path, sizeof path, "%s/no/such/folder/../x.sav", argv[1]);
    printf("missing: %d\n", noolith_saved_game_read(str(path), &back) != NULL);
    printf("done\n");
    return 0;
}
