// The player's game through the C interface on a converted game: a new game's actor walked,
// its weapon drawn and fired, a hit taken, the actor saved and read back, the UI's input and
// the main menu. What it prints is checked by the tests for what it must say (the numbers
// depend on the game).
//
//   player <converted game folder> <level>
#include "noolith.h"

#include <cmath>
#include <cstdlib>
#include <cstdio>
#include <string>
#include <vector>

namespace
{
std::string Text(NoolithStr s) { return std::string(s.data ? s.data : "", s.size); }

void Collect(void* user, NoolithStr text) { static_cast<std::vector<std::string>*>(user)->push_back(Text(text)); }

std::vector<std::string> Run(NoolithEngine* engine, const std::string& code)
{
    std::vector<std::string> out;
    if (!noolith_engine_run_string(engine, noolith_str(code), Collect, &out))
    {
        std::printf("lua failed: %s\n", Text(noolith_last_error()).c_str());
    }
    return out;
}

void Log(void*, int32_t level, NoolithStr text)
{
    if (level == NOOLITH_LOG_ERROR)
    {
        std::printf("ERROR %s\n", Text(text).c_str());
    }
}

void PrintStatus(const char* when, const NoolithActorStatus& s)
{
    std::printf("%s: health %.3f power %.3f radiation %.3f weight %.2f of %.2f%s%s%s\n", when, s.health, s.power, s.radiation, s.weight, s.max_weight, s.cant_walk ? " cant_walk" : "", s.cant_sprint ? " cant_sprint" : "", s.dead ? " dead" : "");
}

// The front end's side of the hands: a new motion is played, lasting 0.3 s.
int lastSerial = -1;
std::string handsSeen;
void PlayHands(NoolithGame* game)
{
    NoolithHands hands = {};
    noolith_game_hands(game, &hands);
    if (hands.motion_serial != lastSerial)
    {
        lastSerial = hands.motion_serial;
        noolith_game_hands_motion_length(game, hands.motion_loops ? 0.0f : 0.3f);
        if (handsSeen.find(Text(hands.motion)) == std::string::npos)
        {
            handsSeen += " " + Text(hands.motion);
        }
    }
}

void Track(void* user, NoolithStr text) { static_cast<std::vector<std::string>*>(user)->push_back(Text(text)); }
} // namespace

int main(int argc, char** argv)
{
    if (argc != 3)
    {
        return 2;
    }
    const std::string dir = argv[1], level = argv[2];
    NoolithScriptHost host = {};
    host.log = Log;
    NoolithEngine* engine = noolith_engine_new(noolith_str(dir), &host, NOOLITH_ENGINE_ASSUME_SOUNDS);
    NoolithGame* game = noolith_game_open(noolith_str(dir));
    std::printf("game open %d, actor before %d\n", game != nullptr, noolith_game_has_actor(game));
    NoolithBallistics b = {};
    noolith_game_ballistics(game, &b);
    std::printf("ballistics gravity %.2f, shadow of chernobyl %d\n", b.gravity, b.shadow_of_chernobyl);
    NoolithIni* system = noolith_game_system_ini(game);
    std::printf("system.ltx actor section %d\n", noolith_ini_section_exist(system, noolith_str("actor")));
    noolith_ini_free(system);

    const bool started = noolith_engine_start(engine);
    noolith_engine_set_level_name(engine, noolith_str(level));
    const bool newGame = noolith_engine_start_game(engine);
    std::printf("start %d, new game %d\n", started, newGame);
    noolith_game_new_actor(game, engine);
    noolith_game_set_world_level(game, noolith_str(level));
    std::printf("actor %d\n", noolith_game_has_actor(game));
    noolith_game_set_ui_active(game, engine, true);

    std::vector<std::string> at = Run(engine, "local p = alife():actor().position return p.x, p.y, p.z");
    float position[3] = {0, 0, 0};
    for (size_t k = 0; k < at.size() && k < 3; ++k)
    {
        position[k] = std::stof(at[k]);
    }
    NoolithObjectSpawn spawn = {};
    spawn.name = noolith_str("actor");
    spawn.section = noolith_str("actor");
    spawn.clsid = -1;
    for (int k = 0; k < 3; ++k)
    {
        spawn.position[k] = position[k];
    }
    spawn.direction[2] = 1.0f;
    std::printf("actor object %d\n", noolith_engine_spawn_object(engine, &spawn));

    NoolithActorStatus status = {};
    noolith_game_actor_status(game, &status);
    PrintStatus("new game", status);

    // Ten seconds of sprinting about, the weapon updated each frame.
    const float dt = 1.0f / 30.0f;
    NoolithActorMotion sprint = {true, true, true, false};
    const float eye[3] = {position[0], position[1] + 1.6f, position[2]};
    const float forward[3] = {0.0f, 0.0f, 1.0f};
    NoolithShooter still = {0.0f, 0.0f, false, false};
    NoolithWeaponFrame frame = {};
    for (int f = 0; f < 300; ++f)
    {
        position[2] += 5.0f * dt;
        noolith_engine_update_object(engine, 0, 33, position, forward);
        noolith_engine_update_alife(engine, 33);
        noolith_game_update_actor(game, engine, dt, position, 0.0f, &sprint);
        noolith_game_update_weapon(game, engine, dt, eye, forward, &still, 90.0f, &frame);
    }
    noolith_game_actor_status(game, &status);
    PrintStatus("after sprinting", status);

    // The weapon: the second slot's key, then the fire key held, through the game's UI.
    std::vector<std::string> keys = Run(engine, "return bind_to_dik(key_bindings.kWPN_2), bind_to_dik(key_bindings.kWPN_FIRE)");
    const int slot = keys.size() == 2 ? std::stoi(keys[0]) : 0, fire = keys.size() == 2 ? std::stoi(keys[1]) : 0;
    std::printf("keys: slot %d fire %d\n", slot, fire);
    const bool slotTaken = noolith_game_key(game, engine, slot, true);
    noolith_game_key(game, engine, slot, false);
    std::vector<std::string> held = Run(engine, "local i = db.actor:active_item() return db.actor:active_slot(), i and i:section() or 'nothing'");
    std::printf("slot key taken %d: active slot %s, %s\n", slotTaken, held.size() > 0 ? held[0].c_str() : "?", held.size() > 1 ? held[1].c_str() : "?");
    int sounds = 0, shots = 0, shotFrames = 0;
    std::string drawSound, flame;
    for (int f = 0; f < 90; ++f)
    {
        noolith_engine_update_alife(engine, 33);
        noolith_game_update_actor(game, engine, dt, position, 0.0f, nullptr);
        noolith_game_update_weapon(game, engine, dt, eye, forward, &still, 90.0f, &frame);
        PlayHands(game);
        for (size_t i = 0; i < frame.sound_count; ++i)
        {
            if (drawSound.empty())
            {
                drawSound = Text(frame.sounds[i].file);
            }
        }
        sounds += static_cast<int>(frame.sound_count);
    }
    std::printf("drawn: %d sounds, the first %s, weapon shown %d\n", sounds, drawSound.c_str(), noolith_engine_weapon_shown(engine));
    NoolithHands hands = {};
    noolith_game_hands(game, &hands);
    std::printf("hands: visible %d state %d, %s on %s (anchor %s), motions%s\n", hands.visible, hands.state, Text(hands.visual).c_str(), Text(hands.hands_visual).c_str(), Text(hands.anchor).c_str(), handsSeen.c_str());
    noolith_game_key(game, engine, fire, true);
    sounds = 0;
    for (int f = 0; f < 30; ++f)
    {
        noolith_engine_update_alife(engine, 33);
        noolith_game_update_weapon(game, engine, dt, eye, forward, &still, 90.0f, &frame);
        PlayHands(game);
        sounds += static_cast<int>(frame.sound_count);
        shots += static_cast<int>(frame.shot_count);
        if (frame.shot)
        {
            ++shotFrames;
            flame = Text(frame.flame_particles);
        }
        if (frame.shot_count > 0 && shots == static_cast<int>(frame.shot_count))
        {
            const NoolithShot& s = frame.shots[0];
            std::printf("first shot: from %.2f %.2f %.2f, direction z %.3f, speed %.0f, power %.3f, kind %d\n", s.origin[0], s.origin[1], s.origin[2], s.direction[2], s.speed, s.power, s.kind);
        }
    }
    noolith_game_key(game, engine, fire, false);
    noolith_game_release_weapon(game, engine);
    std::printf("fired: %d shots in %d frames, %d sounds, flame %s\n", shots, shotFrames, sounds, flame.c_str());

    NoolithHit hit = {};
    hit.kind = NOOLITH_HIT_FIRE_WOUND;
    hit.power = 0.3f;
    hit.bone = noolith_str("bip01_spine");
    hit.direction[2] = -1.0f;
    hit.who = 0xFFFF;
    hit.weapon = 0xFFFF;
    hit.add_wound = true;
    NoolithActorStatus hurt = {};
    noolith_game_hit_actor(game, engine, &hit, &hurt);
    PrintStatus("hit", hurt);
    std::printf("hit probability %.3f\n", noolith_game_hit_probability(game));

    // Saved and read back.
    const std::string json = Text(noolith_game_actor_json(game));
    const bool read = noolith_game_set_actor_json(game, engine, noolith_str(json));
    const std::string again = Text(noolith_game_actor_json(game));
    std::printf("actor json %zu bytes, read back %d, the same %d\n", json.size(), read, json == again);
    // The level's items: two of its own, one of them taken; one thrown out and moved.
    const float here[3] = {position[0] + 1.0f, position[1], position[2]};
    const uint32_t own = noolith_game_world_add_spawned(game, noolith_str("medkit"), noolith_str("test:1"), here);
    const uint32_t other = noolith_game_world_add_spawned(game, noolith_str("bandage"), noolith_str("test:2"), here);
    const uint32_t thrown = noolith_game_world_add_new(game, noolith_str("bread"), here);
    const float fell[3] = {here[0], here[1] - 0.5f, here[2]};
    noolith_game_world_move(game, thrown, fell);
    const bool taken = noolith_game_world_take(game, other);
    const uint32_t takenAgain = noolith_game_world_add_spawned(game, noolith_str("bandage"), noolith_str("test:2"), here);
    std::string lying;
    noolith_game_world_items(game, [](void* user, const NoolithWorldItem* item) {
        char line[256];
        std::snprintf(line, sizeof line, " %s(%s, y %+.1f)", Text(item->section).c_str(), Text(item->spawn_key).c_str(), item->position[1]);
        *static_cast<std::string*>(user) += line; }, &lying);
    std::printf("world: own %d, taken %d, taken one again %u, thrown %d; lying%s\n", own != 0, taken, takenAgain, thrown != 0, lying.c_str());
    const std::string world = Text(noolith_game_world_json(game));
    std::printf("world json read back %d\n", noolith_game_set_world_json(game, noolith_str(world)));

    // Nothing to pick up where nothing lies; the tip; the use key not pressed.
    const float feet[3] = {position[0], position[1], position[2]};
    std::printf("pickup %u, use %d\n", noolith_game_update_pickup(game, engine, feet, eye, forward, nullptr, nullptr), noolith_game_peek_use_request(game));
    noolith_game_show_use_tip(game, engine, 0xFFFF);

    // The UI.
    noolith_engine_ui_frame(engine, 1000);
    const bool dialog = noolith_engine_game_dialog_open(engine);
    std::printf("dialog open %d, needs cursor %d\n", dialog, noolith_engine_ui_needs_cursor(engine));
    std::vector<std::string> tracks;
    bool random = false;
    const size_t music = noolith_engine_menu_music(engine, Track, &tracks, &random);
    const bool menu = noolith_engine_show_main_menu(engine, true);
    const bool active = noolith_engine_is_main_menu_active(engine);
    noolith_engine_ui_frame(engine, 1100);
    const bool cursor = noolith_engine_ui_needs_cursor(engine);
    size_t quads = 0;
    const NoolithDrawQuad* drawn = noolith_engine_draw_list(engine, &quads);
    int textured = 0;
    for (size_t i = 0; i < quads; ++i)
    {
        textured += drawn[i].texture.size > 0 && drawn[i].screen.x2 > drawn[i].screen.x1;
        if (std::getenv("NOOLITH_PLAYER_QUADS"))
        {
            std::printf("  quad %s at %.0f,%.0f-%.0f,%.0f color %08x\n", Text(drawn[i].texture).c_str(), drawn[i].screen.x1, drawn[i].screen.y1, drawn[i].screen.x2, drawn[i].screen.y2, drawn[i].color);
        }
    }
    std::printf("main menu frame: %zu quads, %d textured\n", quads, textured);
    const bool moved = noolith_engine_ui_mouse_move(engine, 512.0f, 384.0f);
    noolith_engine_show_main_menu(engine, false);
    std::printf("main menu %d active %d cursor %d mouse taken %d, music %zu tracks, then active %d\n", menu, active, cursor, moved, music, noolith_engine_is_main_menu_active(engine));
    std::printf("key kESCAPE %d, game time %d\n", noolith_key_from_name(noolith_str("kESCAPE")), noolith_engine_game_time(engine) > 0);

    // The monsters walking the level, in order of their ids (none near the start of Zaton in
    // these few seconds: what is checked is that what comes is whole).
    struct Poses
    {
        size_t seen = 0;
        int last = -1;
        bool ordered = true, sane = true;
    } poses;
    const size_t poseCount = noolith_engine_each_creature_pose(engine, [](void* user, const NoolithCreaturePose* pose) {
        Poses& p = *static_cast<Poses*>(user);
        ++p.seen;
        p.ordered = p.ordered && static_cast<int>(pose->id) > p.last;
        p.last = pose->id;
        p.sane = p.sane && pose->movement <= 2 && pose->position[0] == pose->position[0];
    }, &poses);
    std::printf("creature poses %zu: counted %d, by id %d, sane %d\n", poseCount, poses.seen == poseCount, poses.ordered, poses.sane);
    noolith_game_set_ui_active(game, engine, false);
    noolith_engine_free(engine);
    // The game outlives the engine: the actor is still there, and goes to the next level's.
    std::printf("after the engine: actor %d\n", noolith_game_has_actor(game));
    NoolithEngine* next = noolith_engine_new(noolith_str(dir), &host, NOOLITH_ENGINE_ASSUME_SOUNDS);
    noolith_engine_start(next);
    std::printf("attached to the next %d\n", noolith_game_attach(game, next));
    noolith_engine_free(next);
    noolith_game_free(game);
    std::printf("done\n");
    return 0;
}
