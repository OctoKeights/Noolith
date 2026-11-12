// game_object's functions for people and monsters (OpenXRay xrGame script_game_object*.cpp): their
// condition, community and relations, the sound player's bookkeeping, space restrictions, and what
// a person's scripts ask of its movement, sight, animations and weapon. ExportPeople adds them to
// game_object's class (ScriptObjects.cpp makes it).
//
// The movement, sight and animation functions keep what the scripts ask for and answer as if it
// were done (the states change at once); walking the paths, turning to look, and playing the
// animations come with the movement and animation managers.

#include "Compiler.h"

#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ini.h"
#include "ScriptCore.h"
#include "ScriptIni.h"
#include "ScriptMath.h"
#include "ScriptPlanner.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <map>
#include <memory>
#include <random>
#include <set>
#include <string>
#include <vector>

namespace noolith::script
{
namespace
{
// The person's or monster's server object (nullptr for anything else).
ServerCreatureAbstract* CreatureOf(const GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife ? dynamic_cast<ServerCreatureAbstract*>(alife->Object(self->id())) : nullptr;
}

// The condition properties (CEntityAlive's conditions()): reading gives the value, setting changes
// it by the value given (ChangeHealth and the others), kept between 0 and 1. The actor's are the
// player's own (game::Actor); a person's or monster's health is its server object's.
game::ActorCondition* PlayerCondition(const GameObject* self)
{
    game::Actor* actor = self->id() == 0 ? self->GetEngine().GameActor() : nullptr;
    return actor ? &actor->condition : nullptr;
}
float GetHealth(const GameObject* self)
{
    if (const game::ActorCondition* player = PlayerCondition(self))
        return player->health;
    const ServerCreatureAbstract* creature = CreatureOf(self);
    return creature ? std::max(creature->health, 0.0f) : 1.0f;
}
void SetHealth(GameObject* self, float change)
{
    if (game::ActorCondition* player = PlayerCondition(self))
        player->health = std::clamp(player->health + change, 0.0f, 1.0f);
    else if (ServerCreatureAbstract* creature = CreatureOf(self))
        creature->health = std::clamp(std::max(creature->health, 0.0f) + change, 0.0f, 1.0f);
}
float GetPsyHealth(const GameObject* self)
{
    const game::ActorCondition* player = PlayerCondition(self);
    return player ? player->psyHealth : self->psyHealth;
}
void SetPsyHealth(GameObject* self, float change)
{
    game::ActorCondition* player = PlayerCondition(self);
    float& value = player ? player->psyHealth : self->psyHealth;
    value = std::clamp(value + change, 0.0f, 1.0f);
}
float GetPower(const GameObject* self)
{
    const game::ActorCondition* player = PlayerCondition(self);
    return player ? player->power : self->power;
}
void SetPower(GameObject* self, float change)
{
    game::ActorCondition* player = PlayerCondition(self);
    float& value = player ? player->power : self->power;
    value = std::clamp(value + change, 0.0f, player ? player->maxPower : 1.0f);
}
float GetRadiation(const GameObject* self)
{
    const game::ActorCondition* player = PlayerCondition(self);
    return player ? player->radiation : self->radiation;
}
void SetRadiation(GameObject* self, float change)
{
    game::ActorCondition* player = PlayerCondition(self);
    float& value = player ? player->radiation : self->radiation;
    value = std::clamp(value + change, 0.0f, 1.0f);
}
float GetBleeding(const GameObject* self)
{
    const game::ActorCondition* player = PlayerCondition(self);
    return player ? player->bleeding : self->bleeding;
}
void SetBleeding(GameObject* self, float change)
{
    // CEntityCondition::ChangeBleeding heals the wounds (a negative change); the player's are its own.
    if (!PlayerCondition(self))
        self->bleeding = std::clamp(self->bleeding + change, 0.0f, 1.0f);
}
float GetMorale(const GameObject* self) { return self->morale; }
void SetMorale(GameObject* self, float change) { self->morale = std::clamp(self->morale + change, 0.0f, 1.0f); }

// character_community (CInventoryOwner::CharacterInfo().Community()): its community's name.
const char* CharacterCommunity(const GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const int index = alife ? alife->CommunityOf(self->id()) : -1;
    return index < 0 ? "" : alife->CommunityTable().Name(index).c_str();
}

// spawn_ini: the object's custom data as an ini_file (its server object's spawn_ini).
luabind::object ObjectSpawnIni(lua_State* L, const GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    luabind::object serverObject = alife ? alife->ScriptObject(self->id()) : luabind::object();
    if (!serverObject.is_valid() || luabind::type(serverObject) == LUA_TNIL)
        return luabind::object();
    return luabind::call_member<luabind::object>(serverObject, "spawn_ini");
}

// relation (CEntityAlive::tfGetRelationType, ALife::ERelationType: friend 0, neutral 1, enemy 2):
// people as RELATION_REGISTRY::GetRelationType has it, from the general goodwill and
// game_relations' attitude thresholds; a monster against anyone else an enemy (monster
// communities aren't ported), and one of its own kind a friend.
int ObjectRelation(const GameObject* self, const GameObject* who)
{
    if (!who)
        return -1;
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    if (!alife)
        return 1;
    const ServerDynamicObject* from = alife->Object(self->id());
    const ServerDynamicObject* to = alife->Object(who->id());
    const bool fromPerson = dynamic_cast<const ServerTraderAbstract*>(from) != nullptr;
    const bool toPerson = dynamic_cast<const ServerTraderAbstract*>(to) != nullptr;
    if (fromPerson && toPerson)
    {
        Ini* ini = engine.SystemIni();
        auto Threshold = [&](const char* line, int fallback) {
            const std::string* value = ini ? ini->ReadString("game_relations", line) : nullptr;
            return value ? std::atoi(value->c_str()) : fallback;
        };
        static const int neutral = Threshold("attitude_neutal_threshold", -300); // sic, as X-Ray reads it
        static const int friendly = Threshold("attitude_friend_threshold", 1000);
        const int attitude = alife->GeneralGoodwill(self->id(), who->id());
        return attitude < neutral ? 2 : attitude >= friendly ? 0 : 1;
    }
    if (from && to && from->sectionName == to->sectionName)
        return 0;
    return 2;
}

// invulnerable (CCustomMonster's): hits do it no harm. Kept for the host to read.
bool GetInvulnerable(const GameObject* self) { return self->invulnerable; }
void SetInvulnerable(GameObject* self, bool value) { self->invulnerable = value; }

// set_npc_position: where it stands now (on the level graph's ground).
void SetNpcPosition(GameObject* self, const Fvector& position)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife())
        alife->Teleport(self->id(), position);
    self->desc.position[0] = position.x;
    self->desc.position[1] = position.y;
    self->desc.position[2] = position.z;
}

// The NPC sound player (CSoundPlayer): sound_prefix and add_sound. A sound collection is the
// files prefix.ogg and prefix0.ogg .. prefix<max_count - 1>.ogg under $game_sounds$, after the
// player's own prefix, for each of the comma-separated prefixes (CSoundCollection); collections are
// kept by their names, as X-Ray's sound collection storage does, since every person adds the same.
std::shared_ptr<const std::vector<std::string>> SoundCollection(Engine& engine, const std::string& playerPrefix, const std::string& prefixes, uint32_t maxCount)
{
    using Collections = std::map<std::string, std::shared_ptr<const std::vector<std::string>>>;
    std::shared_ptr<void>& kept = engine.Singleton("sound_collections");
    if (!kept)
        kept = std::make_shared<Collections>();
    Collections& collections = *static_cast<Collections*>(kept.get());
    const std::string key = playerPrefix + "|" + prefixes + "|" + std::to_string(maxCount);
    if (auto it = collections.find(key); it != collections.end())
        return it->second;
    auto files = std::make_shared<std::vector<std::string>>();
    const std::string root = engine.DataDir() + "/sounds/";
    // A collection asks for up to max_count + 1 names, and each voice makes its own collections:
    // the .ogg files of each folder are listed once (lower-case names) and looked up, rather than
    // asking the disk for every name (thousands of times when people come online).
    using Folders = std::map<std::string, std::set<std::string>>;
    std::shared_ptr<void>& keptFolders = engine.Singleton("sound_folders");
    if (!keptFolders)
        keptFolders = std::make_shared<Folders>();
    Folders& folders = *static_cast<Folders*>(keptFolders.get());
    auto Lower = [](std::string text) {
        std::transform(text.begin(), text.end(), text.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        return text;
    };
    auto Exists = [&](std::string name) {
        std::replace(name.begin(), name.end(), '\\', '/');
        name = Lower(name);
        const size_t slash = name.rfind('/');
        const std::string folder = slash == std::string::npos ? std::string() : name.substr(0, slash);
        auto found = folders.find(folder);
        if (found == folders.end())
        {
            std::set<std::string> names;
            for (const std::string& file : engine.GetHost().ListFiles(root + folder, "*.ogg"))
                names.insert(Lower(file));
            found = folders.emplace(folder, std::move(names)).first;
        }
        return found->second.count(name.substr(slash == std::string::npos ? 0 : slash + 1) + ".ogg") != 0;
    };
    size_t start = 0;
    while (start <= prefixes.size())
    {
        size_t comma = prefixes.find(',', start);
        if (comma == std::string::npos)
            comma = prefixes.size();
        std::string item = prefixes.substr(start, comma - start);
        item.erase(0, item.find_first_not_of(" \t"));
        item.erase(item.find_last_not_of(" \t") + 1);
        start = comma + 1;
        if (item.empty())
            continue;
        const std::string name = playerPrefix + item;
        if (Exists(name))
            files->push_back(name);
        for (uint32_t i = 0; i < maxCount; ++i)
            if (Exists(name + std::to_string(i)))
                files->push_back(name + std::to_string(i));
    }
    collections[key] = files;
    return files;
}

const char* GetSoundPrefix(const GameObject* self) { return self->soundPrefix.c_str(); }
void SetSoundPrefix(GameObject* self, const char* prefix) { self->soundPrefix = prefix ? prefix : ""; }
// add_sound: how many sounds the collection has; 0 if the internal type has one already.
uint32_t AddSoundBone(GameObject* self, const char* prefix, uint32_t maxCount, int type, uint32_t priority, uint32_t mask, uint32_t internalType, const char* bone)
{
    (void)type;
    (void)priority;
    (void)mask;
    (void)bone;
    if (self->sounds.count(internalType))
        return 0;
    auto collection = SoundCollection(self->GetEngine(), self->soundPrefix, prefix ? prefix : "", maxCount);
    self->sounds[internalType] = collection;
    return static_cast<uint32_t>(collection->size());
}
uint32_t AddSound(GameObject* self, const char* prefix, uint32_t maxCount, int type, uint32_t priority, uint32_t mask, uint32_t internalType)
{
    return AddSoundBone(self, prefix, maxCount, type, priority, mask, internalType, "bip01_head");
}
void RemoveSound(GameObject* self, uint32_t internalType) { self->sounds.erase(internalType); }
// sniper_update_rate (CAI_Stalker): the scheduler updates it at its shortest interval however far away.
bool GetSniperUpdateRate(const GameObject* self) { return self->sniperUpdateRate; }
void SetSniperUpdateRate(GameObject* self, bool value) { self->sniperUpdateRate = value; }
// set_sound_mask: -1 silences everything it says (the scripts' reset of a sound theme).
void SetSoundMask(GameObject* self, uint32_t mask)
{
    self->soundMask = mask;
    if (mask == 0xFFFFFFFFu)
        self->StopSounds();
}

// play_sound (CSoundPlayer::play): a sound of the collection added under the internal type (that
// id of it, else one at random), said after a start delay between the two times (ms); it counts as
// active until its length and a stop delay have gone by. The sound is said where the head is
// (X-Ray plays it on bip01_head) and stays there.
void PlaySoundFull(GameObject* self, uint32_t internalType, uint32_t maxStart, uint32_t minStart, uint32_t maxStop, uint32_t minStop, int id)
{
    auto it = self->sounds.find(internalType);
    if (it == self->sounds.end() || !it->second || it->second->empty())
        return;
    const std::vector<std::string>& files = *it->second;
    static std::mt19937 random(0x50D);
    auto Between = [](uint32_t low, uint32_t high) {
        return high > low ? low + static_cast<uint32_t>(random() % (high - low)) : high;
    };
    const size_t index = id >= 0 && static_cast<size_t>(id) < files.size() ? static_cast<size_t>(id) : random() % files.size();
    Host& host = self->GetEngine().GetHost();
    const uint32_t now = host.TimeGlobal();
    const uint32_t start = Between(minStart, maxStart);
    SoundPlay play;
    play.name = files[index];
    play.positioned = true;
    const Fvector at = self->position();
    play.position[0] = at.x;
    play.position[1] = at.y + 1.7f; // about where the head is
    play.position[2] = at.z;
    play.delay = static_cast<float>(start) / 1000.0f;
    GameObject::PlayingSound sound;
    sound.handle = host.StartSound(play);
    if (sound.handle == 0)
        return;
    sound.startTime = now + start;
    sound.stopTime = sound.startTime + host.SoundLength(play.name) + Between(minStop, maxStop);
    self->playingSounds.push_back(sound);
}
void PlaySound1(GameObject* self, uint32_t type) { PlaySoundFull(self, type, 0, 0, 0, 0, -1); }
void PlaySound2(GameObject* self, uint32_t type, uint32_t maxStart) { PlaySoundFull(self, type, maxStart, 0, 0, 0, -1); }
void PlaySound3(GameObject* self, uint32_t type, uint32_t maxStart, uint32_t minStart) { PlaySoundFull(self, type, maxStart, minStart, 0, 0, -1); }
void PlaySound4(GameObject* self, uint32_t type, uint32_t maxStart, uint32_t minStart, uint32_t maxStop)
{
    PlaySoundFull(self, type, maxStart, minStart, maxStop, 0, -1);
}
void PlaySound5(GameObject* self, uint32_t type, uint32_t maxStart, uint32_t minStart, uint32_t maxStop, uint32_t minStop)
{
    PlaySoundFull(self, type, maxStart, minStart, maxStop, minStop, -1);
}

// active_sound_count([only_playing]): the sounds it says that aren't over yet; only_playing leaves
// out those still waiting for their start.
int ActiveSoundCountOnly(GameObject* self, bool onlyPlaying)
{
    const uint32_t now = self->GetEngine().GetHost().TimeGlobal();
    auto& sounds = self->playingSounds;
    sounds.erase(std::remove_if(sounds.begin(), sounds.end(), [now](const GameObject::PlayingSound& s) { return now >= s.stopTime; }), sounds.end());
    int count = 0;
    for (const GameObject::PlayingSound& s : sounds)
        if (!onlyPlaying || now >= s.startTime)
            ++count;
    return count;
}
int ActiveSoundCount(GameObject* self) { return ActiveSoundCountOnly(self, false); }
bool GetDeathSoundEnabled(const GameObject* self) { return self->deathSoundEnabled; }
void SetDeathSoundEnabled(GameObject* self, bool value) { self->deathSoundEnabled = value; }

// The space restrictions (CRestrictedObject, CSpaceRestrictionManager): names kept as X-Ray keeps
// them, comma-separated, each once. Nothing keeps people to them yet (they don't plan their own paths).
std::vector<std::string> RestrictionNames(const char* text)
{
    std::vector<std::string> names;
    const std::string all = text ? text : "";
    size_t start = 0;
    while (start <= all.size())
    {
        size_t comma = all.find(',', start);
        if (comma == std::string::npos)
            comma = all.size();
        std::string name = all.substr(start, comma - start);
        name.erase(0, name.find_first_not_of(" \t"));
        name.erase(name.find_last_not_of(" \t") + 1);
        if (!name.empty() && std::find(names.begin(), names.end(), name) == names.end())
            names.push_back(name);
        start = comma + 1;
    }
    return names;
}
std::string JoinRestrictions(const std::vector<std::string>& names)
{
    std::string text;
    for (const std::string& name : names)
        text += (text.empty() ? "" : ",") + name;
    return text;
}
void ChangeRestrictions(std::string& current, const char* change, bool add)
{
    std::vector<std::string> names = RestrictionNames(current.c_str());
    for (const std::string& name : RestrictionNames(change))
    {
        auto it = std::find(names.begin(), names.end(), name);
        if (add && it == names.end())
            names.push_back(name);
        else if (!add && it != names.end())
            names.erase(it);
    }
    current = JoinRestrictions(names);
}
const char* OutRestrictions(const GameObject* self) { return self->outRestrictions.c_str(); }
const char* InRestrictions(const GameObject* self) { return self->inRestrictions.c_str(); }
const char* BaseOutRestrictions(const GameObject* self) { return self->baseOutRestrictions.c_str(); }
const char* BaseInRestrictions(const GameObject* self) { return self->baseInRestrictions.c_str(); }
void AddRestrictions(GameObject* self, const char* out, const char* in)
{
    ChangeRestrictions(self->outRestrictions, out, true);
    ChangeRestrictions(self->inRestrictions, in, true);
}
void RemoveRestrictions(GameObject* self, const char* out, const char* in)
{
    ChangeRestrictions(self->outRestrictions, out, false);
    ChangeRestrictions(self->inRestrictions, in, false);
}
void RemoveAllRestrictions(GameObject* self)
{
    // CRestrictedObject::remove_all_restrictions: back to the base ones.
    self->outRestrictions = self->baseOutRestrictions;
    self->inRestrictions = self->baseInRestrictions;
}

// general_goodwill (RELATION_REGISTRY's): this one's goodwill toward the other.
int GeneralGoodwill(const GameObject* self, const GameObject* who)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife && who ? alife->GeneralGoodwill(self->id(), who->id()) : 0;
}

// goodwill, set_goodwill, change_goodwill (CScriptGameObject::GetGoodwill and the rest): this one's
// personal goodwill toward the other.
int PersonalGoodwill(const GameObject* self, const GameObject* who)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife && who ? alife->Goodwill(self->id(), who->id()) : 0;
}
void SetPersonalGoodwill(GameObject* self, int goodwill, const GameObject* who)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife(); alife && who)
        alife->SetGoodwill(self->id(), who->id(), goodwill);
}
void ChangePersonalGoodwill(GameObject* self, int delta, const GameObject* who)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife(); alife && who)
        alife->SetGoodwill(self->id(), who->id(), alife->Goodwill(self->id(), who->id()) + delta);
}
// reset_goodwill (Clear Sky Enhanced Edition, for the dead: RELATION_REGISTRY::ClearRelations).
void ResetGoodwill(GameObject* self)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife())
        alife->ClearRelations(self->id());
}

// community_goodwill, set_community_goodwill, change_community_goodwill (GetCommunityGoodwill_obj
// and the rest): the community's goodwill toward this one.
int ObjectCommunityGoodwill(const GameObject* self, const char* community)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife && community ? alife->CommunityGoodwill(alife->CommunityTable().Index(community), self->id()) : 0;
}
void SetObjectCommunityGoodwill(GameObject* self, const char* community, int goodwill)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife(); alife && community)
        alife->SetCommunityGoodwill(alife->CommunityTable().Index(community), self->id(), goodwill);
}
void ChangeObjectCommunityGoodwill(GameObject* self, const char* community, int delta)
{
    if (ALifeSimulator* alife = self->GetEngine().ALife(); alife && community)
    {
        const int index = alife->CommunityTable().Index(community);
        alife->SetCommunityGoodwill(index, self->id(), alife->CommunityGoodwill(index, self->id()) + delta);
    }
}

bool GetTakeItemsEnabled(const GameObject* self) { return self->takeItemsEnabled; }
void SetTakeItemsEnabled(GameObject* self, bool value) { self->takeItemsEnabled = value; }
bool GetCanSelectWeapon(const GameObject* self) { return self->canSelectWeapon; }
void SetCanSelectWeapon(GameObject* self, bool value) { self->canSelectWeapon = value; }

// What isn't ported yet answers as X-Ray does with nothing going on: no sight (it sees nothing),
// no wounds, no talk; the callbacks for enemies and patrol points are kept for when they are.
bool ObjectSee(const GameObject*, const GameObject*) { return false; }
bool ObjectCriticallyWounded(const GameObject*) { return false; }
bool ObjectIsTalking(const GameObject*) { return false; }
void SetEnemyCallback(GameObject*) {}
void SetEnemyCallbackFn(GameObject*, luabind::object) {}
void SetEnemyCallbackMethod(GameObject*, luabind::object, luabind::object) {}
void SetPatrolExtrapolateCallback(GameObject*) {}
void SetPatrolExtrapolateCallbackFn(GameObject*, luabind::object) {}
void SetPatrolExtrapolateCallbackMethod(GameObject*, luabind::object, luabind::object) {}
void ApplyLoopholeDirectionDistance(GameObject*, float) {}
void DebugPlanner(GameObject*, const ScriptActionPlanner*) {}

// CEntity's team, squad and group (the server object's), and change_team.
int Team(const GameObject* self)
{
    const ServerCreatureAbstract* creature = CreatureOf(self);
    return creature ? creature->team : 0;
}
int Squad(const GameObject* self)
{
    const ServerCreatureAbstract* creature = CreatureOf(self);
    return creature ? creature->squad : 0;
}
int Group(const GameObject* self)
{
    const ServerCreatureAbstract* creature = CreatureOf(self);
    return creature ? creature->group : 0;
}
void ChangeTeam(GameObject* self, uint8_t team, uint8_t squad, uint8_t group)
{
    if (ServerCreatureAbstract* creature = CreatureOf(self))
    {
        creature->team = team;
        creature->squad = squad;
        creature->group = group;
    }
}
// info_add and info_clear: the debug text over its head (shown by X-Ray's debug builds only).
void InfoAdd(GameObject*, const char*) {}
void InfoClear(GameObject*) {}

// Money (CInventoryOwner::get_money): the player's own for the actor, a person's from its server
// object; give_money adds to it.
int Money(const GameObject* self)
{
    if (self->id() == 0)
        if (const game::Actor* player = self->GetEngine().GameActor())
            return player->money;
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerTraderAbstract* trader = alife ? dynamic_cast<const ServerTraderAbstract*>(alife->Object(self->id())) : nullptr;
    return trader ? static_cast<int>(trader->money) : 0;
}
void GiveMoney(GameObject* self, int amount)
{
    if (self->id() == 0)
        if (game::Actor* player = self->GetEngine().GameActor())
        {
            player->money += amount;
            return;
        }
    ALifeSimulator* alife = self->GetEngine().ALife();
    if (ServerTraderAbstract* trader = alife ? dynamic_cast<ServerTraderAbstract*>(alife->Object(self->id())) : nullptr)
        trader->money = static_cast<uint32_t>(std::max(0, static_cast<int>(trader->money) + amount));
}
// character_rank and rank (CInventoryOwner::Rank, CAI_Stalker::GetRank): a person's rank, its
// server object's; 0 for anything else, as X-Ray gives. set_character_rank sets it.
int CharacterRank(const GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerTraderAbstract* trader = alife ? dynamic_cast<const ServerTraderAbstract*>(alife->Object(self->id())) : nullptr;
    return trader ? trader->rank() : 0;
}
void SetCharacterRank(GameObject* self, int rank)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    if (ServerTraderAbstract* trader = alife ? dynamic_cast<ServerTraderAbstract*>(alife->Object(self->id())) : nullptr)
        trader->set_rank(rank);
}

// get_monster_hit_info (CBaseMonster's hit memory): who hit it last, when and from where. Hits on
// monsters aren't kept yet, so it says nobody has (who nil, time 0), as for a monster never hit.
struct MonsterHitInfo
{
    GameObject* who = nullptr;
    uint32_t time = 0;
    Fvector direction;
};
MonsterHitInfo GetMonsterHitInfo(const GameObject*) { return MonsterHitInfo{}; }

// get_visual_name: its model (the server object's).
const char* VisualName(const GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerCreatureAbstract* creature = alife ? dynamic_cast<const ServerCreatureAbstract*>(alife->Object(self->id())) : nullptr;
    return creature ? creature->visualName.c_str() : "";
}

// Talking and trading (CInventoryOwner, CAI_Trader): the flags and dialogs the scripts set, kept
// for when dialogs and trading are ported; the trade's prices aren't read yet.
bool IsTalkEnabled(const GameObject* self) { return self->talkEnabled; }
void EnableTalk(GameObject* self) { self->talkEnabled = true; }
void DisableTalk(GameObject* self) { self->talkEnabled = false; }
void AllowBreakTalkDialog(GameObject* self, bool value) { self->breakTalkAllowed = value; }
void EnableTrade(GameObject* self) { self->tradeEnabled = true; }
void DisableTrade(GameObject* self) { self->tradeEnabled = false; }
bool IsTradeEnabled(const GameObject* self) { return self->tradeEnabled; }
void SetStartDialog(GameObject* self, const char* dialog) { self->startDialog = dialog ? dialog : ""; }
void RestoreDefaultStartDialog(GameObject* self) { self->startDialog.clear(); }
void SetTipText(GameObject* self, const char* text) { self->tipText = text ? text : ""; }
void SetTipTextDefault(GameObject* self) { self->tipText.clear(); }
void BuyCondition(GameObject*, ScriptIni*, const char*) {}
void BuyConditionFactors(GameObject*, float, float) {}
void SellCondition(GameObject*, ScriptIni*, const char*) {}
void SellConditionFactors(GameObject*, float, float) {}
void BuySupplies(GameObject*, ScriptIni*, const char*) {}
void BuyItemConditionFactor(GameObject*, float) {}
// object(section) and object(index): an item it carries; no inventories on people yet.
GameObject* ItemBySection(const GameObject*, const char*) { return nullptr; }
GameObject* ItemByIndex(const GameObject*, int) { return nullptr; }

// The memory's objects (memory_visible_objects, memory_sound_objects, memory_hit_objects): for
// loops over them find none, since nothing is seen, heard or felt yet.
int NoMoreMemories(lua_State*) { return 0; }
luabind::object NoMemories(lua_State* L, const GameObject*)
{
    lua_pushcfunction(L, &NoMoreMemories);
    luabind::object iterator(luabind::from_stack(L, -1));
    lua_pop(L, 1);
    return iterator;
}

// CStalkerMovementManager's script functions: the states asked for are the states it's in.
void SetBodyState(GameObject* self, int state) { self->person.bodyState = state; }
void SetMovementType(GameObject* self, int type) { self->person.movementType = type; }
void SetMentalState(GameObject* self, int state) { self->person.mentalState = state; }
int BodyState(const GameObject* self) { return self->person.bodyState; }
int MovementType(const GameObject* self) { return self->person.movementType; }
int MentalState(const GameObject* self) { return self->person.mentalState; }
void SetPathType(GameObject* self, int type) { self->person.pathType = type; }
int PathType(const GameObject* self) { return self->person.pathType; }
void SetDetailPathType(GameObject* self, int type) { self->person.detailPathType = type; }
int DetailPathType(const GameObject* self) { return self->person.detailPathType; }
void SetDestLevelVertexId(GameObject* self, uint32_t vertex) { self->person.destLevelVertex = vertex; }
uint32_t DestLevelVertexId(const GameObject* self) { return self->person.destLevelVertex; }
void ClearDesiredPosition(GameObject* self) { self->person.hasDesiredPosition = false; }
void SetDesiredPosition(GameObject* self, const Fvector* position)
{
    self->person.hasDesiredPosition = position != nullptr;
    if (position)
        self->person.desiredPosition = *position;
}
void ClearDesiredDirection(GameObject* self) { self->person.hasDesiredDirection = false; }
void SetDesiredDirection(GameObject* self, const Fvector* direction)
{
    self->person.hasDesiredDirection = direction != nullptr;
    if (direction)
        self->person.desiredDirection = *direction;
}
void SetPatrolPath(GameObject* self, const char* path, int start, int route, bool random)
{
    self->person.patrolPath = path ? path : "";
    self->person.patrolStart = start;
    self->person.patrolRoute = route;
    self->person.patrolRandom = random;
}
const char* PatrolPath(const GameObject* self) { return self->person.patrolPath.c_str(); }
// path_completed: no path is walked by the scripts' wishes yet, so none is ever under way.
bool PathCompleted(const GameObject*) { return true; }
void PatrolPathMakeInactual(GameObject*) {}
void SetDestGameVertexId(GameObject* self, uint16_t vertex) { self->person.destGameVertex = vertex; }
// is_there_items_to_pickup: no items are seen yet (CAI_Stalker's m_item_manager has none).
bool IsThereItemsToPickup(const GameObject*) { return false; }
// activate_slot: the slot the person is to hold (CInventory::Activate); its items aren't carried yet.
void ActivateSlot(GameObject* self, uint32_t slot) { self->person.activeSlot = slot; }
void EnableMovement(GameObject* self, bool value) { self->person.movementEnabled = value; }
bool MovementEnabled(GameObject* self) { return self->person.movementEnabled; }
bool IsBodyTurning(const GameObject*) { return false; }
void SetMovementSelectionType(GameObject*, int) {}
bool SpecialDangerMove(const GameObject*) { return false; }
void SetSpecialDangerMove(GameObject*, bool) {}
void GroupThrowTimeInterval(GameObject*, uint32_t) {}

// accessible (CRestrictedObject): a position or level vertex on the level graph. Nothing keeps
// people out of their restrictors yet, so any cell of the graph is.
const ai::LevelGraph* LevelGraphOf(const GameObject* self)
{
    Engine& engine = self->GetEngine();
    return engine.LevelName().empty() ? nullptr : engine.Graphs().Level(engine.LevelName());
}
bool AccessibleVertex(const GameObject* self, uint32_t vertex)
{
    const ai::LevelGraph* graph = LevelGraphOf(self);
    return graph && graph->ValidVertexId(vertex);
}
bool AccessiblePosition(const GameObject* self, const Fvector& position)
{
    const ai::LevelGraph* graph = LevelGraphOf(self);
    const float at[3] = {position.x, position.y, position.z};
    return graph && graph->ValidVertexId(graph->VertexId(at));
}
// accessible_nearest: the vertex nearest the position, and where it is (out_value).
uint32_t AccessibleNearest(const GameObject* self, const Fvector& position, Fvector& result)
{
    const ai::LevelGraph* graph = LevelGraphOf(self);
    result = position;
    if (!graph)
        return 0xFFFFFFFFu;
    const float at[3] = {position.x, position.y, position.z};
    const uint32_t vertex = graph->VertexNear(at);
    if (graph->ValidVertexId(vertex))
    {
        float p[3];
        graph->Position(vertex, p);
        result.set(p[0], p[1], p[2]);
    }
    return vertex;
}

// CSightManager: where it's asked to look (set_sight's forms), as sight_params gives it back.
struct SightParams
{
    GameObject* m_object = nullptr;
    Fvector m_vector;
    int m_sight_type = 0;
};
void SightTypeVectorDelay(GameObject* self, int type, const Fvector* vector, uint32_t)
{
    self->person.sightType = type;
    self->person.sightObject = 0xFFFF;
    if (vector)
        self->person.sightVector = *vector;
}
void SightTypeTorsoPath(GameObject* self, int type, bool torso, bool)
{
    self->person.sightType = type;
    self->person.sightObject = 0xFFFF;
    self->person.sightTorso = torso;
}
void SightTypeVectorTorso(GameObject* self, int type, const Fvector& vector, bool torso)
{
    self->person.sightType = type;
    self->person.sightObject = 0xFFFF;
    self->person.sightVector = vector;
    self->person.sightTorso = torso;
}
void SightTypeVector(GameObject* self, int type, const Fvector* vector) { SightTypeVectorDelay(self, type, vector, 0); }
void SightObject(GameObject* self, GameObject* object)
{
    self->person.sightType = 4; // eSightTypeObject
    self->person.sightObject = object ? object->id() : 0xFFFF;
}
void SightObjectTorso(GameObject* self, GameObject* object, bool torso)
{
    SightObject(self, object);
    self->person.sightTorso = torso;
}
void SightObjectFire(GameObject* self, GameObject* object, bool torso, bool fire)
{
    SightObjectTorso(self, object, torso);
    if (fire)
        self->person.sightType = 9; // eSightTypeFireObject
}
void SightObjectFirePitch(GameObject* self, GameObject* object, bool torso, bool fire, bool) { SightObjectFire(self, object, torso, fire); }
SightParams GetSightParams(const GameObject* self)
{
    SightParams params;
    params.m_sight_type = self->person.sightType;
    params.m_vector = self->person.sightVector;
    if (self->person.sightObject != 0xFFFF)
        params.m_object = self->GetEngine().FindObject(self->person.sightObject);
    return params;
}

// The script animations (CStalkerAnimationManager::add_script_animation): queued for the model to
// play, the first one playing; none play yet, so they wait.
void AddAnimation(GameObject* self, const char* name, bool handUsage, bool useMovementController)
{
    self->person.animations.push_back(GameObject::PersonState::Animation{name ? name : "", handUsage, useMovementController});
}
void AddAnimationAt(GameObject* self, const char* name, bool handUsage, Fvector, Fvector, bool)
{
    AddAnimation(self, name, handUsage, false);
}
void ClearAnimations(GameObject* self) { self->person.animations.clear(); }
int AnimationCount(const GameObject* self) { return static_cast<int>(self->person.animations.size()); }

// CObjectHandler: what it's asked to do with an item. People have no inventory yet: no weapon,
// nothing in their hands.
void SetItem(GameObject* self, int action)
{
    self->person.itemAction = action;
    self->person.itemObject = 0xFFFF;
}
void SetItemObject(GameObject* self, int action, GameObject* item)
{
    self->person.itemAction = action;
    self->person.itemObject = item ? item->id() : 0xFFFF;
}
void SetItemObjectQueue(GameObject* self, int action, GameObject* item, uint32_t) { SetItemObject(self, action, item); }
void SetItemObjectQueueTime(GameObject* self, int action, GameObject* item, uint32_t, uint32_t) { SetItemObject(self, action, item); }
GameObject* NoItem(const GameObject*) { return nullptr; }
bool WeaponStrapped(const GameObject*) { return false; }
bool WeaponUnstrapped(const GameObject*) { return true; }
bool IsWeaponGoingToBeStrapped(const GameObject*, const GameObject*) { return false; }

// No memory or sight yet: no enemy, danger, or smart cover.
GameObject* BestEnemy(const GameObject*) { return nullptr; }
luabind::object BestDanger(const GameObject*) { return luabind::object(); }
bool InSmartCover(const GameObject*) { return false; }
void UseSmartCoversOnly(GameObject*, bool) {}
bool GetUseSmartCoversOnly(const GameObject*) { return false; }

} // namespace

void PreparePerson(GameObject& object)
{
    // CRestrictedObject: the restrictions its server object came with.
    ALifeSimulator* alife = object.GetEngine().ALife();
    if (const ServerMonsterAbstract* monster = alife ? dynamic_cast<const ServerMonsterAbstract*>(alife->Object(object.id())) : nullptr)
    {
        object.baseOutRestrictions = object.outRestrictions = JoinRestrictions(RestrictionNames(monster->outSpaceRestrictors.c_str()));
        object.baseInRestrictions = object.inRestrictions = JoinRestrictions(RestrictionNames(monster->inSpaceRestrictors.c_str()));
    }
    // CAI_Stalker's sounds: the voice of its specific character (snd_config,
    // "characters_voice\human_01\stalker\"), which the sound themes' files follow.
    if (const ServerTraderAbstract* trader = alife ? dynamic_cast<const ServerTraderAbstract*>(alife->Object(object.id())) : nullptr;
        trader && !trader->specificCharacter.empty())
        if (const game::SpecificCharacter* character = alife->Characters().Find(trader->specificCharacter))
            object.soundPrefix = character->soundConfig;
}

void ExportPeople(Engine& engine, luabind::class_<GameObject>& gameObject)
{
    using namespace luabind;
    using namespace luabind::policy;
    module(engine.State())
    [
        class_<SightParams>("CSightParams")
            .def(constructor<>())
            .def_readonly("m_object", &SightParams::m_object)
            .def_readonly("m_vector", &SightParams::m_vector)
            .def_readonly("m_sight_type", &SightParams::m_sight_type),
        class_<MonsterHitInfo>("MonsterHitInfo")
            .def_readonly("who", &MonsterHitInfo::who)
            .def_readonly("time", &MonsterHitInfo::time)
            .def_readonly("direction", &MonsterHitInfo::direction)
    ];
    gameObject
        .def("motivation_action_manager", &GameObject::MotivationPlanner)
        .property("health", &GetHealth, &SetHealth)
        .property("psy_health", &GetPsyHealth, &SetPsyHealth)
        .property("power", &GetPower, &SetPower)
        .property("radiation", &GetRadiation, &SetRadiation)
        .property("bleeding", &GetBleeding, &SetBleeding)
        .property("morale", &GetMorale, &SetMorale)
        .def("character_community", &CharacterCommunity)
        .def("character_rank", &CharacterRank)
        .def("rank", &CharacterRank)
        .def("set_character_rank", &SetCharacterRank)
        .def("get_monster_hit_info", &GetMonsterHitInfo)
        .def("spawn_ini", &ObjectSpawnIni)
        .def("relation", &ObjectRelation)
        .def("invulnerable", &GetInvulnerable)
        .def("invulnerable", &SetInvulnerable)
        .def("set_npc_position", &SetNpcPosition)
        .def("see", &ObjectSee)
        .def("critically_wounded", &ObjectCriticallyWounded)
        .def("is_talking", &ObjectIsTalking)
        .def("set_enemy_callback", &SetEnemyCallback)
        .def("set_enemy_callback", &SetEnemyCallbackFn)
        .def("set_enemy_callback", &SetEnemyCallbackMethod)
        .def("set_patrol_extrapolate_callback", &SetPatrolExtrapolateCallback)
        .def("set_patrol_extrapolate_callback", &SetPatrolExtrapolateCallbackFn)
        .def("set_patrol_extrapolate_callback", &SetPatrolExtrapolateCallbackMethod)
        .def("apply_loophole_direction_distance", &ApplyLoopholeDirectionDistance)
        .def("debug_planner", &DebugPlanner)
        .def("sound_prefix", &GetSoundPrefix)
        .def("sound_prefix", &SetSoundPrefix)
        .def("sniper_update_rate", &GetSniperUpdateRate)
        .def("sniper_update_rate", &SetSniperUpdateRate)
        .def("add_sound", &AddSound)
        .def("add_sound", &AddSoundBone)
        .def("add_combat_sound", &AddSoundBone)
        .def("remove_sound", &RemoveSound)
        .def("set_sound_mask", &SetSoundMask)
        .def("active_sound_count", &ActiveSoundCount)
        .def("active_sound_count", &ActiveSoundCountOnly)
        .def("play_sound", &PlaySound1)
        .def("play_sound", &PlaySound2)
        .def("play_sound", &PlaySound3)
        .def("play_sound", &PlaySound4)
        .def("play_sound", &PlaySound5)
        .def("play_sound", &PlaySoundFull)
        .def("death_sound_enabled", &GetDeathSoundEnabled)
        .def("death_sound_enabled", &SetDeathSoundEnabled)
        .def("out_restrictions", &OutRestrictions)
        .def("in_restrictions", &InRestrictions)
        .def("base_out_restrictions", &BaseOutRestrictions)
        .def("base_in_restrictions", &BaseInRestrictions)
        .def("add_restrictions", &AddRestrictions)
        .def("remove_restrictions", &RemoveRestrictions)
        .def("remove_all_restrictions", &RemoveAllRestrictions)
        .def("general_goodwill", &GeneralGoodwill)
        .def("goodwill", &PersonalGoodwill)
        .def("set_goodwill", &SetPersonalGoodwill)
        .def("change_goodwill", &ChangePersonalGoodwill)
        .def("reset_goodwill", &ResetGoodwill)
        .def("community_goodwill", &ObjectCommunityGoodwill)
        .def("set_community_goodwill", &SetObjectCommunityGoodwill)
        .def("change_community_goodwill", &ChangeObjectCommunityGoodwill)
        .def("take_items_enabled", &GetTakeItemsEnabled)
        .def("take_items_enabled", &SetTakeItemsEnabled)
        .def("can_select_weapon", &GetCanSelectWeapon)
        .def("can_select_weapon", &SetCanSelectWeapon)
        .def("team", &Team)
        .def("squad", &Squad)
        .def("group", &Group)
        .def("change_team", &ChangeTeam)
        .def("info_add", &InfoAdd)
        .def("info_clear", &InfoClear)
        .def("money", &Money)
        .def("give_money", &GiveMoney)
        .def("get_visual_name", &VisualName)
        .def("is_talk_enabled", &IsTalkEnabled)
        .def("enable_talk", &EnableTalk)
        .def("disable_talk", &DisableTalk)
        .def("allow_break_talk_dialog", &AllowBreakTalkDialog)
        .def("enable_trade", &EnableTrade)
        .def("disable_trade", &DisableTrade)
        .def("is_trade_enabled", &IsTradeEnabled)
        .def("set_start_dialog", &SetStartDialog)
        .def("restore_default_start_dialog", &RestoreDefaultStartDialog)
        .def("set_tip_text", &SetTipText)
        .def("set_tip_text_default", &SetTipTextDefault)
        .def("buy_condition", &BuyCondition)
        .def("buy_condition", &BuyConditionFactors)
        .def("sell_condition", &SellCondition)
        .def("sell_condition", &SellConditionFactors)
        .def("buy_supplies", &BuySupplies)
        .def("buy_item_condition_factor", &BuyItemConditionFactor)
        .def("object", &ItemBySection)
        .def("object", &ItemByIndex)
        .def("memory_visible_objects", &NoMemories)
        .def("memory_sound_objects", &NoMemories)
        .def("memory_hit_objects", &NoMemories)
        .def("set_body_state", &SetBodyState)
        .def("set_movement_type", &SetMovementType)
        .def("set_mental_state", &SetMentalState)
        .def("body_state", &BodyState)
        .def("target_body_state", &BodyState)
        .def("movement_type", &MovementType)
        .def("target_movement_type", &MovementType)
        .def("mental_state", &MentalState)
        .def("target_mental_state", &MentalState)
        .def("set_path_type", &SetPathType)
        .def("path_type", &PathType)
        .def("set_detail_path_type", &SetDetailPathType)
        .def("detail_path_type", &DetailPathType)
        .def("set_dest_level_vertex_id", &SetDestLevelVertexId)
        .def("level_vertex_id_dest", &DestLevelVertexId)
        .def("set_desired_position", &ClearDesiredPosition)
        .def("set_desired_position", &SetDesiredPosition)
        .def("set_desired_direction", &ClearDesiredDirection)
        .def("set_desired_direction", &SetDesiredDirection)
        .def("set_patrol_path", &SetPatrolPath)
        .def("patrol", &PatrolPath)
        .def("path_completed", &PathCompleted)
        .def("patrol_path_make_inactual", &PatrolPathMakeInactual)
        .def("inactualize_patrol_path", &PatrolPathMakeInactual)
        .def("set_dest_game_vertex_id", &SetDestGameVertexId)
        .def("is_there_items_to_pickup", &IsThereItemsToPickup)
        .def("activate_slot", &ActivateSlot)
        .def("movement_enabled", &EnableMovement)
        .def("movement_enabled", &MovementEnabled)
        .def("is_body_turning", &IsBodyTurning)
        .def("set_movement_selection_type", &SetMovementSelectionType)
        .def("special_danger_move", &SpecialDangerMove)
        .def("special_danger_move", &SetSpecialDangerMove)
        .def("group_throw_time_interval", &GroupThrowTimeInterval)
        .def("accessible", &AccessiblePosition)
        .def("accessible", &AccessibleVertex)
        .def("accessible_nearest", &AccessibleNearest, out_value<3>())
        .def("set_sight", &SightTypeVectorDelay)
        .def("set_sight", &SightTypeTorsoPath)
        .def("set_sight", &SightTypeVectorTorso)
        .def("set_sight", &SightTypeVector)
        .def("set_sight", &SightObject)
        .def("set_sight", &SightObjectTorso)
        .def("set_sight", &SightObjectFire)
        .def("set_sight", &SightObjectFirePitch)
        .def("sight_params", &GetSightParams)
        .def("add_animation", &AddAnimation)
        .def("add_animation", &AddAnimationAt)
        .def("clear_animations", &ClearAnimations)
        .def("animation_count", &AnimationCount)
        .def("set_item", &SetItem)
        .def("set_item", &SetItemObject)
        .def("set_item", &SetItemObjectQueue)
        .def("set_item", &SetItemObjectQueueTime)
        .def("best_weapon", &NoItem)
        .def("active_item", &NoItem)
        .def("weapon_strapped", &WeaponStrapped)
        .def("weapon_unstrapped", &WeaponUnstrapped)
        .def("is_weapon_going_to_be_strapped", &IsWeaponGoingToBeStrapped)
        .def("best_enemy", &BestEnemy)
        .def("best_danger", &BestDanger)
        .def("in_smart_cover", &InSmartCover)
        .def("use_smart_covers_only", &UseSmartCoversOnly)
        .def("use_smart_covers_only", &GetUseSmartCoversOnly);
}
} // namespace noolith::script
