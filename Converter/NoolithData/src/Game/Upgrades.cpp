#include "NoolithData/Game/Upgrades.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>

namespace noolith::game
{
namespace
{
std::string UpgradeLine(const Ini& ini, const std::string& section, const char* line)
{
    const std::string* text = ini.ReadString(section, line);
    return text ? *text : std::string();
}

std::vector<std::string> UpgradeList(const std::string& text)
{
    std::vector<std::string> out;
    for (uint32_t i = 0, n = ItemCount(text); i < n; ++i)
    {
        std::string item = GetItem(text, i);
        if (!item.empty())
            out.push_back(std::move(item));
    }
    return out;
}

bool Contains(const std::vector<std::string>& list, const std::string& value)
{
    return std::find(list.begin(), list.end(), value) != list.end();
}
} // namespace

UpgradeManager::Root* UpgradeManager::RootOf(const std::string& itemSection)
{
    if (const auto it = roots.find(itemSection); it != roots.end())
        return it->second.get();
    // Root::construct: the item's "upgrades" groups and its scheme.
    if (!system->SectionExist(itemSection))
        return nullptr;
    const std::string list = UpgradeLine(*system, itemSection, "upgrades");
    if (list.empty())
        return nullptr;
    auto root = std::make_unique<Root>();
    root->scheme = UpgradeLine(*system, itemSection, "upgrade_scheme");
    Root* out = root.get();
    roots[itemSection] = std::move(root);
    for (const std::string& group : UpgradeList(list))
    {
        out->groups.push_back(group);
        AddGroup(group, itemSection, *out);
    }
    return out;
}

void UpgradeManager::AddGroup(const std::string& groupId, const std::string& parent, Root& root)
{
    // Manager::add_group: a group met again only gains the new parent.
    const bool isNew = groups.find(groupId) == groups.end();
    Group& group = groups[groupId];
    if (!Contains(group.parents, parent))
        group.parents.push_back(parent);
    if (isNew)
    {
        group.id = groupId;
        group.elements = UpgradeList(UpgradeLine(*system, groupId, "elements"));
    }
    // (By value: adding the elements' own groups can move the map's nodes' contents? No, but the
    // list is small and this keeps the loop safe from the recursion.)
    const std::vector<std::string> elements = group.elements;
    for (const std::string& element : elements)
        AddUpgrade(element, groupId, root);
}

void UpgradeManager::AddUpgrade(const std::string& upgradeId, const std::string& groupId, Root& root)
{
    if (!Contains(root.upgrades, upgradeId))
        root.upgrades.push_back(upgradeId);
    if (upgrades.find(upgradeId) != upgrades.end())
        return;
    if (!system->SectionExist(upgradeId))
        return;
    // Upgrade::construct
    Upgrade u;
    u.id = upgradeId;
    u.group = groupId;
    u.name = UpgradeLine(*system, upgradeId, "name");
    u.description = UpgradeLine(*system, upgradeId, "description");
    u.icon = UpgradeLine(*system, upgradeId, "icon");
    u.section = UpgradeLine(*system, upgradeId, "section");
    u.preconditionFunctor = UpgradeLine(*system, upgradeId, "precondition_functor");
    u.preconditionParameter = UpgradeLine(*system, upgradeId, "precondition_parameter");
    u.effectFunctor = UpgradeLine(*system, upgradeId, "effect_functor");
    u.effectParameter = UpgradeLine(*system, upgradeId, "effect_parameter");
    u.prereqFunctor = UpgradeLine(*system, upgradeId, "prereq_functor");
    u.prereqParameter = UpgradeLine(*system, upgradeId, "prereq_params");
    u.effects = UpgradeList(UpgradeLine(*system, upgradeId, "effects"));
    u.properties = UpgradeList(UpgradeLine(*system, upgradeId, "property"));
    const std::string known = UpgradeLine(*system, upgradeId, "known");
    u.known = !known.empty() && Ini::IsBool(known);
    const std::string index = UpgradeLine(*system, upgradeId, "scheme_index");
    if (ItemCount(index) >= 2)
    {
        u.schemeX = std::atoi(GetItem(index, 0).c_str());
        u.schemeY = std::atoi(GetItem(index, 1).c_str());
    }
    const std::vector<std::string> opened = u.effects;
    upgrades[upgradeId] = std::move(u);
    for (const std::string& group : opened)
        AddGroup(group, upgradeId, root);
}

std::string UpgradeManager::Scheme(const std::string& itemSection)
{
    const Root* root = RootOf(itemSection);
    return root ? root->scheme : std::string();
}

std::vector<const UpgradeManager::Upgrade*> UpgradeManager::UpgradesOf(const std::string& itemSection)
{
    std::vector<const Upgrade*> out;
    if (const Root* root = RootOf(itemSection))
        for (const std::string& id : root->upgrades)
            if (const Upgrade* u = Find(id))
                out.push_back(u);
    return out;
}

const UpgradeManager::Upgrade* UpgradeManager::Find(const std::string& upgradeId) const
{
    const auto it = upgrades.find(upgradeId);
    return it != upgrades.end() ? &it->second : nullptr;
}

const UpgradeManager::Upgrade* UpgradeManager::ByIndex(const std::string& itemSection, int x, int y)
{
    for (const Upgrade* u : UpgradesOf(itemSection))
        if (u->schemeX == x && u->schemeY == y)
            return u;
    return nullptr;
}

bool UpgradeManager::HasGroup(const std::vector<std::string>& installed, const std::string& groupId) const
{
    // CInventoryItem::has_upgrade_group
    for (const std::string& id : installed)
        if (const Upgrade* u = Find(id); u && u->group == groupId)
            return true;
    return false;
}

UpgradeResult UpgradeManager::CanInstall(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& upgradeId, bool loading)
{
    const Root* root = RootOf(itemSection);
    const Upgrade* upgrade = Find(upgradeId);
    if (!root || !upgrade || !Contains(root->upgrades, upgradeId))
        return UpgradeResult::NoSuch;
    if (loading)
        return UpgradeResult::Ok;
    // UpgradeBase::can_install
    if (!upgrade->known)
        return UpgradeResult::Unknown;
    if (Contains(installed, upgradeId))
        return UpgradeResult::Installed;
    // Group::can_install: what the group builds on, then the others of the group.
    UpgradeResult result = UpgradeResult::Ok;
    if (const auto g = groups.find(upgrade->group); g != groups.end())
    {
        for (const std::string& parent : g->second.parents)
        {
            const Upgrade* p = Find(parent);
            if (!p)
                continue; // the root
            const bool missing = clearSkyRules ? !Contains(installed, parent) : !HasGroup(installed, p->group);
            if (missing)
            {
                result = UpgradeResult::Parents;
                break;
            }
        }
        if (result == UpgradeResult::Ok)
            for (const std::string& other : g->second.elements)
                if (other != upgradeId && Contains(installed, other))
                {
                    result = UpgradeResult::Group;
                    break;
                }
    }
    // Upgrade::can_install: the scripts' precondition.
    const int script = host.precondition && !upgrade->preconditionFunctor.empty()
        ? host.precondition(upgrade->preconditionFunctor, upgrade->preconditionParameter, upgrade->section) : 0;
    switch (script)
    {
    case 0: return result;
    case 1:
        if (clearSkyRules)
            return result != UpgradeResult::Ok ? result : UpgradeResult::PreconditionMoney;
        return UpgradeResult::CantDo;
    case 2: return result != UpgradeResult::Ok ? result : UpgradeResult::PreconditionQuest;
    default: return UpgradeResult::Ok;
    }
}

bool UpgradeManager::Install(const std::string& itemSection, std::vector<std::string>& installed, const std::string& upgradeId, bool loading)
{
    if (CanInstall(itemSection, installed, upgradeId, loading) != UpgradeResult::Ok)
        return false;
    const Upgrade* upgrade = Find(upgradeId);
    // (X-Ray stops on an upgrade whose settings section is missing or empty.)
    if (!upgrade || upgrade->section.empty() || !system->SectionExist(upgrade->section))
        return false;
    if (host.effect && !upgrade->effectFunctor.empty())
        host.effect(upgrade->effectFunctor, upgrade->effectParameter, upgrade->section, loading);
    if (!Contains(installed, upgradeId))
        installed.push_back(upgradeId);
    return true;
}

void UpgradeManager::InitInstall(const std::string& itemSection, std::vector<std::string>& installed)
{
    if (!RootOf(itemSection))
        return;
    for (const std::string& id : UpgradeList(UpgradeLine(*system, itemSection, "installed_upgrades")))
        Install(itemSection, installed, id, true);
}

bool UpgradeManager::MakeKnown(const std::string& upgradeId)
{
    const auto it = upgrades.find(upgradeId);
    if (it == upgrades.end())
        return false;
    it->second.known = true;
    return true;
}

bool UpgradeManager::IsKnown(const std::string& upgradeId) const
{
    const Upgrade* u = Find(upgradeId);
    return u && u->known;
}

std::string UpgradeManager::Prerequisites(const std::string& upgradeId) const
{
    const Upgrade* u = Find(upgradeId);
    return u && host.prerequisites && !u->prereqFunctor.empty() ? host.prerequisites(u->prereqFunctor, u->prereqParameter, u->section) : std::string();
}

float UpgradeManager::Value(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& line, float fallback) const
{
    const std::string* base = system->ReadString(itemSection, line);
    float value = base && !base->empty() ? static_cast<float>(std::atof(base->c_str())) : fallback;
    for (const std::string& id : installed)
        if (const Upgrade* u = Find(id))
            if (const std::string* add = system->ReadString(u->section, line); add && !add->empty())
                value += static_cast<float>(std::atof(add->c_str()));
    return value;
}

std::string UpgradeManager::Text(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& line, const std::string& fallback) const
{
    const std::string* base = system->ReadString(itemSection, line);
    std::string value = base ? *base : fallback;
    for (const std::string& id : installed)
        if (const Upgrade* u = Find(id))
            if (const std::string* set = system->ReadString(u->section, line); set && !set->empty())
                value = *set;
    return value;
}
} // namespace noolith::game
