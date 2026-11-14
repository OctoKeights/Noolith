#pragma once

// Item upgrades (OpenXRay xrGame: inventory::upgrade::Manager with its Root, Group and Upgrade;
// CInventoryItem's upgrade list): the tree of upgrades an item's section names, which of them
// can be installed on an item given what it already has, and what the installed ones add to its
// settings. Plain C++, no Unreal: the scripts' functors (the precondition, the effect, the
// text of what's needed) go through the host.

#include "NoolithData/Export.h"

#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
/** UpgradeStateResult. */
enum class UpgradeResult
{
    Ok,
    Unknown,           // result_e_unknown: the player hasn't learned of it
    Installed,         // result_e_installed
    Parents,           // result_e_parents: what it builds on isn't installed
    Group,             // result_e_group: another of its group is installed
    PreconditionMoney, // result_e_precondition_money
    PreconditionQuest, // result_e_precondition_quest
    CantDo,            // result_e_cant_do
    NoSuch             // not an upgrade of this item
};

class UpgradeManager
{
public:
    struct Upgrade
    {
        std::string id, group;          // its section, and the group it's an element of
        std::string name, description, icon, section; // "section": the settings it adds
        std::string preconditionFunctor, preconditionParameter;
        std::string effectFunctor, effectParameter;
        std::string prereqFunctor, prereqParameter;
        std::vector<std::string> effects;    // the groups it opens
        std::vector<std::string> properties; // what it improves, for its tooltip
        int schemeX = -1, schemeY = -1;      // its cell in the upgrade window's scheme
        bool known = false;
    };

    /** The scripts' functors. Left empty, a precondition answers 0 (allowed) and the others do nothing. */
    struct Host
    {
        /** precondition_functor(parameter, section): 0 ok, 1 can't do (no money), 2 the quest isn't done. */
        std::function<int(const std::string& functor, const std::string& parameter, const std::string& section)> precondition;
        /** effect_functor(parameter, section, loading). */
        std::function<void(const std::string& functor, const std::string& parameter, const std::string& section, bool loading)> effect;
        /** prereq_functor(params, section): the text of what the upgrade needs. */
        std::function<std::string(const std::string& functor, const std::string& parameter, const std::string& section)> prerequisites;
    };
    Host host;
    /** Clear Sky's rule: an upgrade needs the upgrade it builds on, not just one of that one's group. */
    bool clearSkyRules = false;

    explicit UpgradeManager(const Ini& systemIni) : system(&systemIni) {}

    /** The item's upgrade scheme (the window's layout), empty if the item can't be upgraded. */
    NOOLITH_DATA_API std::string Scheme(const std::string& itemSection);
    /** Every upgrade in the item's tree. */
    NOOLITH_DATA_API std::vector<const Upgrade*> UpgradesOf(const std::string& itemSection);
    NOOLITH_DATA_API const Upgrade* Find(const std::string& upgradeId) const;
    NOOLITH_DATA_API const Upgrade* ByIndex(const std::string& itemSection, int x, int y);

    /** Upgrade::can_install on an item with those upgrades installed. */
    NOOLITH_DATA_API UpgradeResult CanInstall(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& upgradeId, bool loading = false);
    /** Manager::upgrade_install: on success the upgrade joins the list and its effect functor runs. */
    NOOLITH_DATA_API bool Install(const std::string& itemSection, std::vector<std::string>& installed, const std::string& upgradeId, bool loading = false);
    /** Manager::init_install: the section's installed_upgrades, as a new item comes with them. */
    NOOLITH_DATA_API void InitInstall(const std::string& itemSection, std::vector<std::string>& installed);
    /** Manager::make_known_upgrade / is_known_upgrade. */
    NOOLITH_DATA_API bool MakeKnown(const std::string& upgradeId);
    NOOLITH_DATA_API bool IsKnown(const std::string& upgradeId) const;
    NOOLITH_DATA_API std::string Prerequisites(const std::string& upgradeId) const;

    /**
     * A number of the item's settings with its upgrades: the item section's own value and what
     * each installed upgrade's section adds (CInventoryItem::process_if_exists adds numbers).
     */
    NOOLITH_DATA_API float Value(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& line, float fallback = 0.0f) const;
    /** A setting the upgrades replace (process_if_exists_set: flags and names); the last installed one that has it wins. */
    NOOLITH_DATA_API std::string Text(const std::string& itemSection, const std::vector<std::string>& installed, const std::string& line, const std::string& fallback = "") const;

private:
    struct Group
    {
        std::string id;
        std::vector<std::string> elements, parents; // the upgrades in it; the upgrades (or roots) that open it
    };
    struct Root
    {
        std::string scheme;
        std::vector<std::string> groups, upgrades; // its first groups; every upgrade under it
    };
    Root* RootOf(const std::string& itemSection);
    void AddGroup(const std::string& groupId, const std::string& parent, Root& root);
    void AddUpgrade(const std::string& upgradeId, const std::string& groupId, Root& root);
    bool HasGroup(const std::vector<std::string>& installed, const std::string& groupId) const;

    const Ini* system;
    std::map<std::string, std::unique_ptr<Root>> roots;
    std::map<std::string, Group> groups;
    std::map<std::string, Upgrade> upgrades;
};
} // namespace noolith::game
