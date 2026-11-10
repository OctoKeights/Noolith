#pragma once

// The first-person hands and the item in them, as X-Ray's player_hud (OpenXRay xrGame/player_hud.cpp)
// and CHudItem keep them: the hands model of [actor_hud] with its anchor bones, each item's hud
// section ([wpn_ak74_hud]: the item's model, where the hands and the item sit in front of the camera
// for 4:3 and 16:9 screens, the motions by purpose), and the state of what's in the hands: drawn,
// idle (standing, walking, sprinting), reloading, shooting, holstered. The front end shows the models,
// plays the motions named here, and tells how long each one runs. Plain C++, no Unreal.

#include "NoolithData/Export.h"
#include "NoolithData/Game/Weapon.h"

#include <map>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
struct ItemInfo;
class Actor;

/** hud_item_measures for one screen shape: where the hands go (from the camera) and the item (from its anchor bone). */
struct HudMeasures
{
    float handsPosition[3] = {0.0f, 0.0f, 0.0f};    // X-Ray metres: x right, y up, z forward
    float handsOrientation[3] = {0.0f, 0.0f, 0.0f}; // heading, pitch, bank in degrees (Fmatrix::setHPB)
    float itemPosition[3] = {0.0f, 0.0f, 0.0f};
    float itemOrientation[3] = {0.0f, 0.0f, 0.0f};
};

/** An item's hud section (attachable_hud_item): [wpn_ak74_hud]. */
struct HudItemDesc
{
    std::string section;
    std::string visual;      // "dynamics\weapons\wpn_ak74\wpn_ak74_hud" (the model's game path, no extension)
    bool monolithic = false; // a "visual" rather than "item_visual": Shadow of Chernobyl's models with the hands inside
    int attachPlace = 0;     // which of the hands' anchor bones carries it (attach_place_idx)
    HudMeasures measures[2]; // 4:3, 16:9 (the second falls back to the first when the section has none)
    std::string fireBone;
    float firePoint[3] = {0.0f, 0.0f, 0.0f};  // on the fire bone (X-Ray metres)
    std::string shellBone;
    float shellPoint[3] = {0.0f, 0.0f, 0.0f}; // where shells fly out, on the shell bone
    std::map<std::string, std::string> anims; // "anm_idle" -> "ak74_idle" (the motion's name in the models)

    /** The motion for a purpose ("anm_idle"); nullptr when the section has none. */
    NOOLITH_DATA_API const std::string* Anim(const std::string& key) const;
};

/**
 * The hands and the item they hold. SetItem/Reload/Shoot say what happens; Update runs the clock;
 * the front end plays Motion() whenever MotionSerial() changes and reports the motion's length with
 * SetMotionLength (the motion ends when it runs out, and the next state follows).
 */
class PlayerHud
{
public:
    enum class State
    {
        Hidden,    // nothing in the hands: no models shown
        Showing,   // anm_show plays
        Idle,      // anm_idle / anm_idle_moving / anm_idle_sprint loop
        Reloading, // anm_reload
        Shooting,  // anm_shots
        Hiding     // anm_hide; then the next item, or nothing
    };

    NOOLITH_DATA_API explicit PlayerHud(const Ini* systemIni, const std::string& actorHudSection = "actor_hud");
    NOOLITH_DATA_API ~PlayerHud();

    /** [actor_hud] visual: the hands model ("dynamics\weapons\wpn_hand\wpn_hand_01"); "" when the game has none. */
    const std::string& HandsVisual() const { return handsVisual; }
    /** ancor_0, ancor_1: the hands' bones items attach to. */
    const std::vector<std::string>& Anchors() const { return anchors; }

    /** An item's hud section (its "hud" line) described, read once; nullptr when it has none. */
    NOOLITH_DATA_API const HudItemDesc* DescribeItem(const std::string& itemSection);
    NOOLITH_DATA_API const HudItemDesc* Describe(const std::string& hudSection);

    /** The item taken in hand (nullptr: hands empty): the one there holsters first, then the new one is drawn. */
    NOOLITH_DATA_API void SetItem(const ItemInfo* item);
    /** Plays the reload when idle. */
    NOOLITH_DATA_API void Reload();
    /** Plays the shot (a knife: its swing, the second attack's when second) when idle or shooting. */
    NOOLITH_DATA_API void Shoot(bool second = false);
    /** True while the hands can use the item (not drawing, holstering or reloading). */
    bool Ready() const { return state == State::Idle || state == State::Shooting; }

    /**
     * The hands following the actor for a frame (before Update): the active slot's item drawn (a
     * change holsters first), a shot or a swing for each one the weapon made, the reload played when
     * the actor starts one, and the actor's reload finished when the hands are done with it.
     */
    NOOLITH_DATA_API void Follow(Actor& actor, const Weapon::Frame& frame);

    /** A frame: the current motion's time runs out; the idle follows the player's movement. */
    NOOLITH_DATA_API void Update(float seconds, bool moving, bool sprinting);
    /** The front end played Motion(): how long it runs (seconds; 0 when it has no such motion: it's over at once). */
    void SetMotionLength(float seconds)
    {
        motionLeft = seconds > 0.0f ? seconds : 0.0f;
        motionPending = false;
    }

    /** The item being shown (nullptr while hidden). */
    const HudItemDesc* Current() const { return current; }
    State GetState() const { return state; }
    bool Visible() const { return state != State::Hidden; }
    /** The motion playing (a name in the models) and a serial that changes with each new one. */
    const std::string& Motion() const { return motion; }
    int MotionSerial() const { return motionSerial; }
    bool MotionLoops() const { return state == State::Idle; }
    /** The current item's measures for the screen's shape. */
    NOOLITH_DATA_API const HudMeasures& Measures(bool wideScreen) const;

    /** The names a motion may have in a model: the name, then its numbered variants (name0..name7), as X-Ray looks them up. */
    NOOLITH_DATA_API static std::vector<std::string> MotionVariants(const std::string& name);

private:
    void Play(State next, const char* key, const char* fallbackKey = nullptr);
    void PlayIdle();
    void Advance();

    const Ini* ini = nullptr;
    std::string handsVisual;
    std::vector<std::string> anchors;
    std::map<std::string, HudItemDesc> described;
    std::map<std::string, std::string> hudOfItem; // item section -> hud section ("" when none)

    const HudItemDesc* current = nullptr;
    const HudItemDesc* next = nullptr; // what comes after the holster (nullptr: nothing)
    bool switching = false;            // a SetItem is pending behind the current motion
    State state = State::Hidden;
    std::string motion;
    int motionSerial = 0;
    float motionLeft = 0.0f;
    bool motionPending = false; // played here, not yet started by the front end
    bool reloadSeen = false;    // the actor's reload has started playing
    bool moving = false, sprinting = false;
};
} // namespace noolith::game
