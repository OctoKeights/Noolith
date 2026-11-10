#include "NoolithData/Game/PlayerHud.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Items.h"
#include "NoolithData/Ini.h"

#include <cstdlib>

namespace noolith::game
{
namespace
{
void ReadVec3(const Ini& ini, const std::string& section, const std::string& line, float out[3])
{
    const std::string* text = ini.ReadString(section, line);
    if (!text)
        return;
    for (int i = 0; i < 3; ++i)
        out[i] = static_cast<float>(std::atof(GetItem(*text, i).c_str()));
}

/** The model's game path as the converter names it: no extension. */
std::string ModelPath(std::string path)
{
    const std::size_t dot = path.rfind('.');
    if (dot != std::string::npos && path.find_first_of("\\/", dot) == std::string::npos)
        path.erase(dot);
    return path;
}
} // namespace

const std::string* HudItemDesc::Anim(const std::string& key) const
{
    auto it = anims.find(key);
    return it == anims.end() ? nullptr : &it->second;
}

PlayerHud::PlayerHud(const Ini* systemIni, const std::string& actorHudSection) : ini(systemIni)
{
    if (!ini)
        return;
    if (const std::string* visual = ini->ReadString(actorHudSection, "visual"))
        handsVisual = ModelPath(*visual);
    // ancor_0, ancor_1, ... (the misspelling is X-Ray's).
    for (int i = 0; i < 8; ++i)
    {
        const std::string* bone = ini->ReadString(actorHudSection, "ancor_" + std::to_string(i));
        if (!bone)
            break;
        anchors.push_back(*bone);
    }
}

PlayerHud::~PlayerHud() = default;

const HudItemDesc* PlayerHud::DescribeItem(const std::string& itemSection)
{
    if (!ini)
        return nullptr;
    auto it = hudOfItem.find(itemSection);
    if (it == hudOfItem.end())
    {
        const std::string* hud = ini->ReadString(itemSection, "hud");
        it = hudOfItem.emplace(itemSection, hud ? *hud : std::string()).first;
    }
    return it->second.empty() ? nullptr : Describe(it->second);
}

const HudItemDesc* PlayerHud::Describe(const std::string& hudSection)
{
    if (!ini || !ini->SectionExist(hudSection))
        return nullptr;
    auto it = described.find(hudSection);
    if (it != described.end())
        return &it->second;

    HudItemDesc d;
    d.section = hudSection;
    if (const std::string* visual = ini->ReadString(hudSection, "item_visual"))
        d.visual = ModelPath(*visual);
    else if (const std::string* whole = ini->ReadString(hudSection, "visual"))
    {
        d.visual = ModelPath(*whole);
        d.monolithic = true;
    }
    if (const std::string* place = ini->ReadString(hudSection, "attach_place_idx"))
        d.attachPlace = std::atoi(place->c_str());

    HudMeasures& normal = d.measures[0];
    if (d.monolithic)
    {
        // The whole model sits in front of the camera (hud_item_measures::load_monolithic).
        ReadVec3(*ini, hudSection, "position", normal.itemPosition);
        ReadVec3(*ini, hudSection, "orientation", normal.itemOrientation);
        d.measures[1] = normal;
    }
    else
    {
        ReadVec3(*ini, hudSection, "hands_position", normal.handsPosition);
        ReadVec3(*ini, hudSection, "hands_orientation", normal.handsOrientation);
        ReadVec3(*ini, hudSection, "item_position", normal.itemPosition);
        ReadVec3(*ini, hudSection, "item_orientation", normal.itemOrientation);
        HudMeasures& wide = d.measures[1];
        wide = normal;
        if (ini->LineExist(hudSection, "hands_position_16x9"))
        {
            ReadVec3(*ini, hudSection, "hands_position_16x9", wide.handsPosition);
            ReadVec3(*ini, hudSection, "hands_orientation_16x9", wide.handsOrientation);
        }
    }
    if (const std::string* bone = ini->ReadString(hudSection, "fire_bone"))
    {
        d.fireBone = *bone;
        ReadVec3(*ini, hudSection, "fire_point", d.firePoint);
    }
    if (const std::string* bone = ini->ReadString(hudSection, "shell_bone"))
    {
        d.shellBone = *bone;
        ReadVec3(*ini, hudSection, "shell_point", d.shellPoint);
    }

    if (const Ini::Section* section = ini->FindSection(hudSection))
        for (const Ini::Item& item : section->data)
            if (item.hasValue && item.name.rfind("anm_", 0) == 0)
                d.anims[item.name] = GetItem(item.value, 0); // "ak74_draw" (a comment may follow)
    if (d.anims.empty())
    {
        // Shadow of Chernobyl: the motions in the model have fixed names (CWeapon::animGet).
        d.anims["anm_show"] = "draw";
        d.anims["anm_hide"] = "holster";
        d.anims["anm_idle"] = "idle";
        d.anims["anm_reload"] = "reload";
        d.anims["anm_shots"] = "shoot";
    }
    return &described.emplace(hudSection, std::move(d)).first->second;
}

void PlayerHud::SetItem(const ItemInfo* item)
{
    const HudItemDesc* target = item ? DescribeItem(item->section) : nullptr;
    if (state == State::Hidden)
    {
        if (target)
        {
            current = target;
            Play(State::Showing, "anm_show");
        }
        return;
    }
    if (target == current && !switching)
        return;
    if (target == current && switching && state != State::Hiding)
    {
        // Changed back before the holster began: nothing to do after all.
        switching = false;
        next = nullptr;
        return;
    }
    next = target;
    switching = true;
    if (state == State::Idle)
        Play(State::Hiding, "anm_hide");
}

void PlayerHud::Reload()
{
    if (state == State::Idle && current && current->Anim("anm_reload"))
        Play(State::Reloading, "anm_reload");
}

void PlayerHud::Shoot(bool second)
{
    if ((state != State::Idle && state != State::Shooting) || !current)
        return;
    // Firearms: anm_shots each shot. The knife swings: anm_attack, anm_attack2 (CWeaponKnife::switch2_Attacking).
    if (current->Anim("anm_shots"))
        Play(State::Shooting, "anm_shots");
    else if (second && current->Anim("anm_attack2"))
        Play(State::Shooting, "anm_attack2");
    else if (current->Anim("anm_attack"))
        Play(State::Shooting, "anm_attack");
}

void PlayerHud::Follow(Actor& actor, const Weapon::Frame& frame)
{
    const Item* inHands = actor.ActiveItem();
    SetItem(inHands ? inHands->info : nullptr);
    if (frame.swing)
        Shoot(frame.swingSecond);
    else if (frame.shotCount > 0 && !(actor.weapon.Params() && actor.weapon.Params()->knife))
        Shoot(false);
    if (actor.Reloading())
    {
        if (state == State::Reloading)
            reloadSeen = true;
        else if (reloadSeen || !Visible() || !current || !current->Anim("anm_reload"))
        {
            // The hands are done (or have nothing to play): the magazine is in.
            actor.FinishReload();
            reloadSeen = false;
        }
        else if (state == State::Idle)
            Reload();
    }
    else
        reloadSeen = false;
}

void PlayerHud::Update(float seconds, bool inMoving, bool inSprinting)
{
    if (state == State::Hidden)
        return;
    const bool movementChanged = inMoving != moving || inSprinting != sprinting;
    moving = inMoving;
    sprinting = inSprinting;
    if (state == State::Idle)
    {
        if (movementChanged)
            PlayIdle();
        return;
    }
    if (motionPending)
        return; // the front end hasn't started the motion yet: it doesn't run down before it plays
    motionLeft -= seconds;
    if (motionLeft <= 0.0f)
        Advance();
}

void PlayerHud::Advance()
{
    switch (state)
    {
    case State::Showing:
    case State::Reloading:
    case State::Shooting:
        if (switching)
            Play(State::Hiding, "anm_hide");
        else
            PlayIdle();
        break;
    case State::Hiding:
        current = next;
        next = nullptr;
        switching = false;
        if (current)
            Play(State::Showing, "anm_show");
        else
        {
            state = State::Hidden;
            motion.clear();
            ++motionSerial;
        }
        break;
    default: break;
    }
}

void PlayerHud::Play(State nextState, const char* key, const char* fallbackKey)
{
    state = nextState;
    const std::string* name = current ? current->Anim(key) : nullptr;
    if (!name && fallbackKey && current)
        name = current->Anim(fallbackKey);
    if (!name && current)
        name = current->Anim("anm_idle");
    motion = name ? *name : std::string();
    ++motionSerial;
    motionLeft = 0.0f;
    motionPending = true;
}

void PlayerHud::PlayIdle()
{
    Play(State::Idle, sprinting ? "anm_idle_sprint" : moving ? "anm_idle_moving" : "anm_idle", "anm_idle");
    motionPending = false; // an idle loops: no clock
}

const HudMeasures& PlayerHud::Measures(bool wideScreen) const
{
    static const HudMeasures none;
    return current ? current->measures[wideScreen ? 1 : 0] : none;
}

std::vector<std::string> PlayerHud::MotionVariants(const std::string& name)
{
    std::vector<std::string> names;
    names.push_back(name);
    for (int i = 0; i < 8; ++i)
        names.push_back(name + std::to_string(i));
    return names;
}
} // namespace noolith::game
