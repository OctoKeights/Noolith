#include "NoolithData/Game/Characters.h"

#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiXml.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>

namespace noolith::game
{
namespace
{
constexpr int kRankDelta = 10;       // RANK_DELTA
constexpr int kReputationDelta = 10; // REPUTATION_DELTA

std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

std::string Trim(const std::string& s)
{
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a])))
        ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1])))
        --b;
    return s.substr(a, b - a);
}

std::string ChildText(const ui::XmlNode& node, const char* name, const std::string& fallback = std::string())
{
    const ui::XmlNode* child = node.Child(name);
    return child ? child->text : fallback;
}

int ChildInt(const ui::XmlNode& node, const char* name, int fallback)
{
    const ui::XmlNode* child = node.Child(name);
    return child && !child->text.empty() ? std::atoi(child->text.c_str()) : fallback;
}

int AttributeInt(const ui::XmlNode& node, const char* name, int fallback)
{
    const std::string* a = node.Attribute(name);
    return a ? std::atoi(a->c_str()) : fallback;
}

/** The files [profiles] names under a line, else the ones matching the mask in gameplay\. */
std::vector<std::string> ProfileFiles(const Ini& system, const char* line)
{
    std::vector<std::string> files;
    if (const std::string* names = system.ReadString("profiles", line))
        for (uint32_t i = 0, n = ItemCount(*names); i < n; ++i)
        {
            const std::string name = Trim(GetItem(*names, i));
            if (!name.empty())
                files.push_back(name);
        }
    return files;
}
} // namespace

bool CharacterLibrary::Load(const Ini& system, const ReadFileFn& read)
{
    characters.clear();
    byId.clear();
    profiles.clear();
    const ui::XmlReadFileFn xmlRead = [&](const std::string& path, std::string& text) {
        const std::string prefix = "configs/";
        return read(path.rfind(prefix, 0) == 0 ? path.substr(prefix.size()) : path, text);
    };
    for (const std::string& file : ProfileFiles(system, "specific_characters_files"))
    {
        ui::XmlReader xml;
        if (!xml.Load(xmlRead, "gameplay", file, false) || !xml.Root())
            continue;
        for (const auto& node : xml.Root()->children)
        {
            if (node->name != "specific_character")
                continue;
            SpecificCharacter c;
            if (const std::string* id = node->Attribute("id"))
                c.id = *id;
            if (c.id.empty() || byId.count(c.id))
                continue;
            // CSpecificCharacter::load_shared
            c.noRandom = AttributeInt(*node, "no_random", 0) == 1;
            c.defaultForCommunity = AttributeInt(*node, "team_default", 0) == 1;
            c.startDialog = ChildText(*node, "start_dialog");
            for (const auto& child : node->children)
                if (child->name == "actor_dialog")
                    c.actorDialogs.push_back(child->text);
            c.icon = ChildText(*node, "icon", "ui_npc_u_barman");
            c.name = ChildText(*node, "name");
            c.bio = ChildText(*node, "bio");
            c.visual = ChildText(*node, "visual");
            c.supplies = ChildText(*node, "supplies");
            for (size_t p = c.supplies.find("\\n"); p != std::string::npos; p = c.supplies.find("\\n", p + 1))
                c.supplies.replace(p, 2, "\n");
            c.npcConfig = ChildText(*node, "npc_config");
            c.soundConfig = ChildText(*node, "snd_config");
            c.terrainSection = ChildText(*node, "terrain_sect");
            // (sic: every class read is the first: CSpecificCharacter reads "class" at index 0)
            const int classes = node->ChildCount("class");
            for (int i = 0; i < classes; ++i)
                c.classes.push_back(Lower(ChildText(*node, "class")));
            c.community = Lower(ChildText(*node, "community"));
            c.rank = ChildInt(*node, "rank", kNoRank);
            c.reputation = ChildInt(*node, "reputation", kNoReputation);
            if (const ui::XmlNode* money = node->Child("money"))
            {
                c.moneyMin = AttributeInt(*money, "min", 0);
                c.moneyMax = std::max(AttributeInt(*money, "max", 0), c.moneyMin);
                c.moneyInfinite = AttributeInt(*money, "infinitive", 0) != 0;
            }
            byId[c.id] = characters.size();
            characters.push_back(std::move(c));
        }
    }
    for (const std::string& file : ProfileFiles(system, "files"))
    {
        ui::XmlReader xml;
        if (!xml.Load(xmlRead, "gameplay", file, false) || !xml.Root())
            continue;
        for (const auto& node : xml.Root()->children)
        {
            if (node->name != "character")
                continue;
            CharacterProfile p;
            if (const std::string* id = node->Attribute("id"))
                p.id = *id;
            if (p.id.empty())
                continue;
            // CCharacterInfo::load_shared
            p.specificCharacter = ChildText(*node, "specific_character");
            if (p.specificCharacter.empty())
            {
                p.characterClass = Lower(ChildText(*node, "class"));
                p.rank = ChildInt(*node, "rank", kNoRank);
                p.reputation = ChildInt(*node, "reputation", kNoReputation);
            }
            profiles[p.id] = std::move(p);
        }
    }
    return !characters.empty();
}

const SpecificCharacter* CharacterLibrary::Find(const std::string& id) const
{
    auto it = byId.find(id);
    return it == byId.end() ? nullptr : &characters[it->second];
}

const CharacterProfile* CharacterLibrary::Profile(const std::string& id) const
{
    auto it = profiles.find(id);
    return it == profiles.end() ? nullptr : &it->second;
}

std::string CharacterLibrary::Pick(const std::string& profileId, const std::function<bool(const std::string&)>& taken,
    const std::function<int(int)>& random) const
{
    const CharacterProfile* profile = Profile(profileId);
    if (!profile)
        return Find(profileId) ? profileId : std::string();
    if (!profile->specificCharacter.empty())
        return profile->specificCharacter;
    std::vector<const SpecificCharacter*> checked, defaults;
    for (const SpecificCharacter& c : characters)
    {
        if (c.noRandom)
            continue;
        const bool classFound = std::find(c.classes.begin(), c.classes.end(), profile->characterClass) != c.classes.end();
        if (!profile->characterClass.empty() && !classFound)
            continue;
        if (c.defaultForCommunity)
            defaults.push_back(&c);
        if (profile->rank != kNoRank && std::abs(c.rank - profile->rank) >= kRankDelta)
            continue;
        if (profile->reputation != kNoReputation && std::abs(c.reputation - profile->reputation) >= kReputationDelta)
            continue;
        if (!taken || !taken(c.id))
            checked.push_back(&c);
    }
    const std::vector<const SpecificCharacter*>& from = checked.empty() ? defaults : checked;
    if (from.empty())
        return std::string();
    const int pick = random ? random(static_cast<int>(from.size())) : 0;
    return from[static_cast<size_t>(std::clamp(pick, 0, static_cast<int>(from.size()) - 1))]->id;
}

bool Communities::Load(const Ini& system)
{
    list.clear();
    relations.clear();
    const std::string* text = system.ReadString("game_relations", "communities");
    if (!text)
        return false;
    for (uint32_t i = 0, n = ItemCount(*text); i + 1 < n; i += 2)
        list.emplace_back(Lower(Trim(GetItem(*text, i))), std::atoi(GetItem(*text, i + 1).c_str()));
    // [communities_relations]: a line per community, a value per community in the list's order.
    for (const auto& [name, index] : list)
        if (const std::string* row = system.ReadString("communities_relations", name))
            for (uint32_t j = 0, m = ItemCount(*row); j < m && j < list.size(); ++j)
                relations[{index, list[j].second}] = std::atoi(GetItem(*row, j).c_str());
    return true;
}

int Communities::Index(const std::string& name) const
{
    const std::string n = Lower(name);
    for (const auto& [community, index] : list)
        if (community == n)
            return index;
    return -1;
}

const std::string& Communities::Name(int index) const
{
    static const std::string none;
    for (const auto& [community, i] : list)
        if (i == index)
            return community;
    return none;
}

int Communities::Relation(int from, int to) const
{
    auto it = relations.find({from, to});
    return it == relations.end() ? 0 : it->second;
}

void Communities::SetRelation(int from, int to, int goodwill) { relations[{from, to}] = goodwill; }
} // namespace noolith::game
