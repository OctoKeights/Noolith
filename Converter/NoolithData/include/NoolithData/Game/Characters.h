#pragma once

// The game's characters (OpenXRay xrServerEntities: CSpecificCharacter, specific_character.cpp, and
// CCharacterInfo, character_info.cpp): the specific characters of gameplay\character_desc_*.xml
// (name, icon, community, rank, reputation, model, supplies, dialogs) and the profiles of
// npc_profile.xml, and how a profile picks its specific character
// (CSE_ALifeTraderAbstract::specific_character). Plus the communities and their relations
// (creatures\game_relations.ltx: CHARACTER_COMMUNITY and RELATION_REGISTRY's community part).

#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
constexpr int kNoRank = -2147483647;       // NO_RANK
constexpr int kNoReputation = -2147483647; // NO_REPUTATION

struct SpecificCharacter
{
    std::string id;
    std::string name; // a string table id ("st_..._name", or GENERATE_NAME_<set>)
    std::string icon = "ui_npc_u_barman";
    std::string bio;
    std::vector<std::string> classes;
    std::string community;
    int rank = 0;
    int reputation = 0;
    std::string visual;
    std::string supplies; // ini text ("[spawn]\n...")
    std::string startDialog;
    std::vector<std::string> actorDialogs;
    std::string terrainSection;
    std::string soundConfig;
    std::string npcConfig;
    int moneyMin = 0, moneyMax = 0;
    bool moneyInfinite = false;
    bool noRandom = false;
    bool defaultForCommunity = false;
};

struct CharacterProfile
{
    std::string id;
    std::string specificCharacter; // a fixed one, else chosen by class, rank and reputation
    std::string characterClass;
    int rank = kNoRank;
    int reputation = kNoReputation;
};

class CharacterLibrary
{
public:
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;

    /**
     * The files system.ltx's [profiles] names (specific_characters_files, files), from the configs
     * folder's gameplay\ (read reads a file there, relative to the configs folder).
     */
    NOOLITH_DATA_API bool Load(const Ini& system, const ReadFileFn& read);

    NOOLITH_DATA_API const SpecificCharacter* Find(const std::string& id) const;
    NOOLITH_DATA_API const CharacterProfile* Profile(const std::string& id) const;
    /**
     * CSE_ALifeTraderAbstract::specific_character: a profile's own character, else one of the
     * characters of its class near its rank and reputation that isn't taken yet (taken: already
     * given to someone), else one of its class's community defaults. random(n) gives 0..n-1.
     */
    NOOLITH_DATA_API std::string Pick(const std::string& profile, const std::function<bool(const std::string&)>& taken,
        const std::function<int(int)>& random) const;

    size_t Count() const { return characters.size(); }

private:
    std::vector<SpecificCharacter> characters;
    std::map<std::string, size_t> byId;
    std::map<std::string, CharacterProfile> profiles;
};

/** CHARACTER_COMMUNITY and the community relations (game_relations.ltx). */
class Communities
{
public:
    NOOLITH_DATA_API bool Load(const Ini& system);
    /** The community's index (its number in [game_relations] communities); -1 if none. */
    NOOLITH_DATA_API int Index(const std::string& name) const;
    NOOLITH_DATA_API const std::string& Name(int index) const;
    /** [communities_relations]: how a community stands toward another. */
    NOOLITH_DATA_API int Relation(int from, int to) const;
    NOOLITH_DATA_API void SetRelation(int from, int to, int goodwill);

private:
    std::vector<std::pair<std::string, int>> list; // name, index
    std::map<std::pair<int, int>, int> relations;
};
} // namespace noolith::game
