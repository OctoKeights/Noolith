#pragma once

// Items lying in the world, as X-Ray's game keeps them for the player (OpenXRay xrGame: an inventory
// item without a parent, CActor::PickupModeUpdate_COD's choice of what to pick up, the take and drop
// events): the items of each level (placed by level.spawn, or thrown out of the inventory), the ones
// the player has taken (so they don't come back with the level), and which one the player looks at.
// Plain C++, no Unreal: the front end shows the items and says which ones it can see.

#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace noolith::game
{
struct Item;

/** An item lying somewhere (X-Ray space, metres). */
struct WorldItem
{
    std::uint32_t id = 0;
    std::string section;
    float position[3] = {0.0f, 0.0f, 0.0f};
    float condition = 1.0f;
    int ammo = -1;        // an ammo box's rounds, a weapon's magazine (-1: as the section has it)
    int ammoType = 0;
    int portions = -1;    // food and medicine (-1: as the section has it)
    std::string spawnKey; // "zaton:1234" for one of level.spawn's (taken ones stay taken); "" for dropped ones
};

/** The items of the level being played and what the player has done with the level's own. */
class World
{
public:
    /** The level being played: its dropped items come back, its taken ones stay taken. */
    NOOLITH_DATA_API void SetLevel(const std::string& level);
    const std::string& Level() const { return level; }

    /** One of the level's own items (level.spawn): added unless the player took it before. Returns its id, 0 if taken. */
    NOOLITH_DATA_API std::uint32_t AddSpawned(const WorldItem& item);
    /** An item thrown out of the inventory, at a place. Returns its id. */
    NOOLITH_DATA_API std::uint32_t AddDropped(const Item& item, const float position[3]);
    /** A new item of a section (an artefact an anomaly threw out), as its section has it. Returns its id. */
    NOOLITH_DATA_API std::uint32_t AddNew(const std::string& section, const float position[3]);
    /** Taken: off the level, and a level item is remembered as taken. */
    NOOLITH_DATA_API bool Take(std::uint32_t id);
    /** Where an item is now (it fell or rolled). */
    NOOLITH_DATA_API void Move(std::uint32_t id, const float position[3]);

    NOOLITH_DATA_API const WorldItem* Find(std::uint32_t id) const;
    /** The items on the level being played. */
    const std::vector<WorldItem>& Items() const { return items; }

    /**
     * CActor::PickupModeUpdate_COD: the item the player can pick up, if any: within 2 m of the
     * actor, its centre within a metre of the view's line, the nearest to that line, and one the
     * front end can see (visible: nothing in the way). Returns its id, 0 if none.
     */
    NOOLITH_DATA_API std::uint32_t PickupCandidate(const float actorPosition[3], const float eye[3], const float direction[3],
        const std::function<bool(const WorldItem&)>& visible) const;

    /** The parts a saved game keeps (JSON object text) and back. */
    NOOLITH_DATA_API std::string ToJson() const;
    NOOLITH_DATA_API bool FromJson(const std::string& json);
    NOOLITH_DATA_API void Clear();

private:
    void Store(); // the level's items into its saved list
    std::string level;
    std::vector<WorldItem> items;
    std::set<std::string> taken;                          // spawn keys taken
    std::map<std::string, std::vector<WorldItem>> dropped; // level -> items thrown out there
    std::uint32_t nextId = 1;
};
} // namespace noolith::game
