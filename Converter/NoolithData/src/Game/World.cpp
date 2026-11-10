#include "NoolithData/Game/World.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Json.h"
#include "NoolithData/Text.h"

#include <algorithm>
#include <cmath>
#include <sstream>

namespace noolith::game
{
namespace
{
void WriteItem(std::ostringstream& o, const WorldItem& w)
{
    o << "{\"section\": \"" << JsonEscape(w.section) << "\", \"position\": [" << w.position[0] << ", " << w.position[1] << ", " << w.position[2]
      << "], \"condition\": " << w.condition << ", \"ammo\": " << w.ammo << ", \"ammoType\": " << w.ammoType << ", \"portions\": " << w.portions << "}";
}

WorldItem ReadItem(const JsonValue& v)
{
    WorldItem w;
    w.section = v.StringOr("section");
    if (const JsonValue* p = v.Find("position"); p && p->type == JsonValue::Type::Array)
        for (std::size_t i = 0; i < 3 && i < p->array.size(); ++i)
            w.position[i] = static_cast<float>(p->array[i].number);
    w.condition = static_cast<float>(v.NumberOr("condition", 1.0));
    w.ammo = static_cast<int>(v.NumberOr("ammo", -1.0));
    w.ammoType = static_cast<int>(v.NumberOr("ammoType", 0.0));
    w.portions = static_cast<int>(v.NumberOr("portions", -1.0));
    return w;
}
} // namespace

void World::Store()
{
    if (level.empty())
        return;
    std::vector<WorldItem>& keep = dropped[level];
    keep.clear();
    for (const WorldItem& w : items)
        if (w.spawnKey.empty())
            keep.push_back(w);
}

void World::SetLevel(const std::string& newLevel)
{
    Store();
    items.clear();
    level = newLevel;
    auto it = dropped.find(level);
    if (it != dropped.end())
        for (WorldItem w : it->second)
        {
            w.id = nextId++;
            items.push_back(w);
        }
}

std::uint32_t World::AddSpawned(const WorldItem& item)
{
    if (!item.spawnKey.empty() && taken.count(item.spawnKey))
        return 0;
    // The same level item twice (the level built again): keep the one there is.
    if (!item.spawnKey.empty())
        for (const WorldItem& w : items)
            if (w.spawnKey == item.spawnKey)
                return w.id;
    WorldItem w = item;
    w.id = nextId++;
    items.push_back(w);
    return w.id;
}

std::uint32_t World::AddDropped(const Item& item, const float position[3])
{
    WorldItem w;
    w.id = nextId++;
    w.section = item.section;
    for (int i = 0; i < 3; ++i)
        w.position[i] = position[i];
    w.condition = item.condition;
    w.ammo = item.ammo;
    w.ammoType = item.ammoType;
    w.portions = item.portions;
    items.push_back(w);
    return w.id;
}

std::uint32_t World::AddNew(const std::string& section, const float position[3])
{
    WorldItem w;
    w.id = nextId++;
    w.section = section;
    for (int i = 0; i < 3; ++i)
        w.position[i] = position[i];
    items.push_back(w);
    return w.id;
}

bool World::Take(std::uint32_t id)
{
    auto it = std::find_if(items.begin(), items.end(), [&](const WorldItem& w) { return w.id == id; });
    if (it == items.end())
        return false;
    if (!it->spawnKey.empty())
        taken.insert(it->spawnKey);
    items.erase(it);
    return true;
}

void World::Move(std::uint32_t id, const float position[3])
{
    for (WorldItem& w : items)
        if (w.id == id)
            for (int i = 0; i < 3; ++i)
                w.position[i] = position[i];
}

const WorldItem* World::Find(std::uint32_t id) const
{
    for (const WorldItem& w : items)
        if (w.id == id)
            return &w;
    return nullptr;
}

std::uint32_t World::PickupCandidate(const float actor[3], const float eye[3], const float direction[3],
    const std::function<bool(const WorldItem&)>& visible) const
{
    float best = 1000.0f;
    const WorldItem* nearest = nullptr;
    for (const WorldItem& w : items)
    {
        const float* a = w.position;
        float d2 = 0.0f;
        for (int i = 0; i < 3; ++i)
            d2 += (a[i] - actor[i]) * (a[i] - actor[i]);
        if (d2 > 4.0f)
            continue; // more than 2 m from the actor
        // The point of the view's line nearest the item: how far the item is off it.
        float along = 0.0f;
        for (int i = 0; i < 3; ++i)
            along += (a[i] - eye[i]) * direction[i];
        float off = 0.0f;
        for (int i = 0; i < 3; ++i)
        {
            const float b = eye[i] + direction[i] * along;
            off += (b - a[i]) * (b - a[i]);
        }
        if (off > 1.0f || along < 0.0f)
            continue;
        if (off < best)
        {
            best = off;
            nearest = &w;
        }
    }
    if (nearest && visible && !visible(*nearest))
        return 0;
    return nearest ? nearest->id : 0;
}

std::string World::ToJson() const
{
    std::ostringstream o;
    o.precision(9);
    o << "{\"taken\": [";
    bool first = true;
    for (const std::string& t : taken)
    {
        o << (first ? "" : ", ") << "\"" << JsonEscape(t) << "\"";
        first = false;
    }
    o << "],\n    \"dropped\": {";
    // The level being played: its items as they are now.
    std::map<std::string, std::vector<WorldItem>> all = dropped;
    if (!level.empty())
    {
        std::vector<WorldItem>& here = all[level];
        here.clear();
        for (const WorldItem& w : items)
            if (w.spawnKey.empty())
                here.push_back(w);
    }
    first = true;
    for (const auto& [lvl, list] : all)
    {
        if (list.empty())
            continue;
        o << (first ? "" : ", ") << "\"" << JsonEscape(lvl) << "\": [";
        for (std::size_t i = 0; i < list.size(); ++i)
        {
            o << (i ? ", " : "");
            WriteItem(o, list[i]);
        }
        o << "]";
        first = false;
    }
    o << "}}";
    return o.str();
}

bool World::FromJson(const std::string& json)
{
    const std::optional<JsonValue> root = ParseJson(json);
    if (!root || root->type != JsonValue::Type::Object)
        return false;
    Clear();
    if (const JsonValue* t = root->Find("taken"); t && t->type == JsonValue::Type::Array)
        for (const JsonValue& v : t->array)
            taken.insert(v.string);
    if (const JsonValue* d = root->Find("dropped"); d && d->type == JsonValue::Type::Object)
        for (const JsonMember& m : d->object)
            if (m.value.type == JsonValue::Type::Array)
                for (const JsonValue& v : m.value.array)
                    dropped[m.name].push_back(ReadItem(v));
    return true;
}

void World::Clear()
{
    level.clear();
    items.clear();
    taken.clear();
    dropped.clear();
}
} // namespace noolith::game
