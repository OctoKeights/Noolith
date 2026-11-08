#include "NoolithData/Game/Actor.h"

#include "NoolithData/Ini.h"
#include "NoolithData/Json.h"
#include "NoolithData/Text.h"
#include "NoolithData/Ui/UiXml.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>
#include <sstream>

namespace noolith::game
{
namespace
{
std::string Trim(const std::string& s)
{
    const auto b = s.find_first_not_of(" \t\r\n");
    if (b == std::string::npos)
        return std::string();
    const auto e = s.find_last_not_of(" \t\r\n");
    return s.substr(b, e - b + 1);
}

float Clamp01(float v) { return std::clamp(v, 0.0f, 1.0f); }
} // namespace

// --- Item --------------------------------------------------------------------------------------

float Item::Weight() const
{
    if (!info)
        return 0.0f;
    // CWeaponAmmo::Weight: the box's weight shares out over its rounds.
    if (info->kind == ItemKind::Ammo)
        return info->weight * static_cast<float>(ammo) / static_cast<float>(std::max(1, info->boxSize));
    return info->weight;
}

float Item::Cost() const
{
    if (!info)
        return 0.0f;
    if (info->kind == ItemKind::Ammo)
        return info->cost * static_cast<float>(ammo) / static_cast<float>(std::max(1, info->boxSize));
    return info->cost;
}

// --- Inventory ---------------------------------------------------------------------------------

Inventory::Inventory(const ItemCatalogue* c) : catalogue(c) {}

void Inventory::Clear()
{
    items.clear();
}

Item* Inventory::Add(const std::string& section, bool toSlotIfFree)
{
    const ItemInfo* info = catalogue ? catalogue->Get(section) : nullptr;
    if (!info)
        return nullptr;
    auto item = std::make_unique<Item>();
    item->id = nextId++;
    item->section = section;
    item->info = info;
    item->portions = info->portions;
    if (info->kind == ItemKind::Ammo)
        item->ammo = info->boxSize;
    if (info->IsWeapon())
        item->ammo = std::min(info->ammoElapsed, info->magSize);
    Item* raw = item.get();
    items.push_back(std::move(item));
    // CInventory::Take: a free slot (an outfit only when it isn't meant for the ruck), else the ruck.
    const bool slotItem = info->slot != NO_SLOT && (info->kind != ItemKind::Outfit || !info->defaultToRuck);
    if (toSlotIfFree && slotItem && CanPutInSlot(raw, info->slot))
        ToSlot(raw, info->slot);
    return raw;
}

void Inventory::AddAmmo(const std::string& section, int rounds)
{
    const ItemInfo* info = catalogue ? catalogue->Get(section) : nullptr;
    if (!info || info->kind != ItemKind::Ammo)
        return;
    while (rounds > 0)
    {
        Item* box = Add(section, false);
        if (!box)
            return;
        box->ammo = std::min(rounds, info->boxSize);
        rounds -= box->ammo;
    }
}

bool Inventory::Remove(const Item* item)
{
    auto it = std::find_if(items.begin(), items.end(), [item](const std::unique_ptr<Item>& i) { return i.get() == item; });
    if (it == items.end())
        return false;
    items.erase(it);
    return true;
}

Item* Inventory::Find(std::uint32_t id) const
{
    for (const auto& i : items)
        if (i->id == id)
            return i.get();
    return nullptr;
}

Item* Inventory::FindSection(const std::string& section) const
{
    for (const auto& i : items)
        if (i->section == section)
            return i.get();
    return nullptr;
}

Item* Inventory::ItemFromSlot(int slot) const
{
    for (const auto& i : items)
        if (i->place == Place::Slot && i->slot == slot)
            return i.get();
    return nullptr;
}

std::vector<Item*> Inventory::Ruck() const
{
    std::vector<Item*> out;
    for (const auto& i : items)
        if (i->place == Place::Ruck)
            out.push_back(i.get());
    return out;
}

std::vector<Item*> Inventory::Belt() const
{
    std::vector<Item*> out;
    for (const auto& i : items)
        if (i->place == Place::Belt)
            out.push_back(i.get());
    return out;
}

std::vector<Item*> Inventory::All() const
{
    std::vector<Item*> out;
    for (const auto& i : items)
        out.push_back(i.get());
    return out;
}

bool Inventory::CanPutInSlot(const Item* item, int slot) const
{
    if (!item || !item->info || slot <= NO_SLOT || slot >= SLOT_COUNT)
        return false;
    if (item->info->slot != slot)
        return false;
    // A helmet doesn't go with an outfit that has its own (CInventory::CanPutInSlot).
    if (slot == HELMET_SLOT && catalogue)
        if (const Item* outfit = ItemFromSlot(OUTFIT_SLOT))
            if (Ini::IsBool(catalogue->String(outfit->section, "helmet_avaliable", "true")) == false)
                return false;
    const Item* there = ItemFromSlot(slot);
    return there == nullptr || there == item;
}

bool Inventory::ToSlot(Item* item, int slot)
{
    if (!item || !item->info || item->info->slot != slot)
        return false;
    if (Item* there = ItemFromSlot(slot); there && there != item)
        ToRuck(there);
    if (!CanPutInSlot(item, slot))
        return false;
    item->place = Place::Slot;
    item->slot = slot;
    // An outfit with its own helmet takes the helmet off.
    if (slot == OUTFIT_SLOT && catalogue && !Ini::IsBool(catalogue->String(item->section, "helmet_avaliable", "true")))
        if (Item* helmet = ItemFromSlot(HELMET_SLOT))
            ToRuck(helmet);
    // A smaller belt (another outfit) puts what doesn't fit into the ruck.
    std::vector<Item*> belt = Belt();
    for (std::size_t i = static_cast<std::size_t>(std::max(0, BeltWidth())); i < belt.size(); ++i)
        ToRuck(belt[i]);
    return true;
}

int Inventory::BeltWidth() const
{
    const Item* outfit = ItemFromSlot(OUTFIT_SLOT);
    const int count = outfit && outfit->info ? outfit->info->artefactCount : 0;
    return std::clamp(count, 0, maxBelt);
}

bool Inventory::CanPutInBelt(const Item* item) const
{
    if (!item || !item->info || !item->info->belt)
        return false;
    if (item->place == Place::Belt)
        return true;
    return static_cast<int>(Belt().size()) < BeltWidth();
}

bool Inventory::ToBelt(Item* item)
{
    if (!CanPutInBelt(item))
        return false;
    item->place = Place::Belt;
    item->slot = NO_SLOT;
    return true;
}

bool Inventory::ToRuck(Item* item)
{
    if (!item)
        return false;
    const bool wasOutfit = item->place == Place::Slot && item->slot == OUTFIT_SLOT;
    item->place = Place::Ruck;
    item->slot = NO_SLOT;
    if (wasOutfit)
        for (Item* a : Belt()) // no outfit, no belt
            if (static_cast<int>(Belt().size()) > BeltWidth())
                a->place = Place::Ruck;
    return true;
}

float Inventory::TotalWeight() const
{
    float w = 0.0f;
    for (const auto& i : items)
        w += i->Weight();
    return w;
}

int Inventory::AmmoCount(const std::string& section) const
{
    int n = 0;
    for (const auto& i : items)
        if (i->section == section && i->info && i->info->kind == ItemKind::Ammo)
            n += i->ammo;
    return n;
}

int Inventory::TakeAmmo(const std::string& section, int rounds)
{
    std::vector<Item*> boxes;
    for (const auto& i : items)
        if (i->section == section && i->info && i->info->kind == ItemKind::Ammo)
            boxes.push_back(i.get());
    std::sort(boxes.begin(), boxes.end(), [](const Item* a, const Item* b) { return a->ammo < b->ammo; });
    int got = 0;
    for (Item* box : boxes)
    {
        const int take = std::min(box->ammo, rounds - got);
        box->ammo -= take;
        got += take;
        if (box->ammo <= 0)
            Remove(box);
        if (got >= rounds)
            break;
    }
    return got;
}

// --- ActorCondition ----------------------------------------------------------------------------

void ActorCondition::Load(const ItemCatalogue& ini, const std::string& s)
{
    auto f = [&](const char* line, float& v) { v = ini.Float(s, line, v); };
    f("satiety_v", satietyV);
    f("radiation_v", radiationV);
    f("satiety_power_v", satietyPowerV);
    f("satiety_health_v", satietyHealthV);
    f("satiety_critical", satietyCritical);
    f("radiation_health_v", radiationHealthV);
    f("bleeding_v", bleedingV);
    f("health_restore_v", healthRestoreV);
    f("psy_health_v", psyHealthV);
    f("alcohol_v", alcoholV);
    f("jump_power", jumpPower);
    f("jump_weight_power", jumpWeightPower);
    f("overweight_jump_k", overweightJumpK);
    f("stand_power", standPower);
    f("walk_power", walkPower);
    f("walk_weight_power", walkWeightPower);
    f("overweight_walk_k", overweightWalkK);
    f("accel_k", accelK);
    f("sprint_k", sprintK);
    f("max_power_leak_speed", powerLeakSpeed);
    f("limping_power_begin", limpingBegin);
    f("limping_power_end", limpingEnd);
    f("cant_walk_power_begin", cantWalkBegin);
    f("cant_walk_power_end", cantWalkEnd);
    f("cant_sprint_power_begin", cantSprintBegin);
    f("cant_sprint_power_end", cantSprintEnd);
    f("max_walk_weight", maxWalkWeight);
}

float ActorCondition::BoostValue(const std::string& type) const
{
    float v = 0.0f;
    for (const Booster& b : boosters)
        if (b.type == type)
            v += b.value;
    return v;
}

void ActorCondition::Eat(const ItemInfo& item)
{
    // CEatableItem::UseBy: the boosters (one of a kind at a time: a new one replaces it), then the
    // instant changes.
    if (item.boostTime > 0.0f)
        for (const auto& [type, value] : item.boosts)
        {
            boosters.erase(std::remove_if(boosters.begin(), boosters.end(), [&](const Booster& b) { return b.type == type; }), boosters.end());
            boosters.push_back({type, value, item.boostTime});
        }
    health = Clamp01(health + item.eatHealth);
    power = Clamp01(power + item.eatPower);
    satiety = Clamp01(satiety + item.eatSatiety);
    radiation = Clamp01(radiation + item.eatRadiation);
    maxPower = Clamp01(maxPower + item.eatMaxPower);
    alcohol = Clamp01(alcohol + item.eatAlcohol);
    if (item.woundsHeal > 0.0f)
        bleeding = std::max(0.0f, bleeding * (1.0f - item.woundsHeal));
}

void ActorCondition::Update(float dt, float realDt, const Motion& motion, float weight, float maxWeight, float restoreHealth,
    float restoreRadiation, float restorePower, float restoreBleeding, float restoreSatiety)
{
    if (IsDead() || dt <= 0.0f)
        return;
    const float load = maxWeight > 0.0f ? weight / maxWeight : 0.0f;

    // Stamina: walking costs, standing gives (ConditionWalk / ConditionStand / ConditionJump).
    if (motion.moving)
    {
        float p = walkPower + walkWeightPower * load * (load > 1.0f ? overweightWalkK : 1.0f);
        p *= dt * (motion.accelerated ? (motion.sprinting ? sprintK : accelK) : 1.0f);
        power -= p;
    }
    else
        power -= standPower * dt;
    if (motion.jumped)
        power -= jumpPower + jumpWeightPower * load * (load > 1.0f ? overweightJumpK : 1.0f);
    const float kMaxPower = 1.0f + std::min(weight, maxWeight) / std::max(maxWeight, 0.001f) + std::max(0.0f, (weight - maxWeight) / 10.0f);
    maxPower = Clamp01(maxPower - powerLeakSpeed * dt * kMaxPower);

    // Satiety (UpdateSatiety): hunger slowly; fed, health and stamina come back.
    if (satiety > 0.0f)
        satiety = Clamp01(satiety - satietyV * dt + restoreSatiety * dt);
    const float satietyK = (satiety - satietyCritical) / (satiety >= satietyCritical ? 1.0f - satietyCritical : satietyCritical);
    float deltaHealth = satietyHealthV * satietyK * dt;
    power += satietyPowerV * satiety * dt;

    // The boosters and the artefacts' restore speeds (CActorCondition::BoostParameters adds them to the rates).
    deltaHealth += (healthRestoreV + BoostValue("health_restore") + restoreHealth) * dt;
    power += (BoostValue("power_restore") + restorePower) * dt;
    radiation -= (BoostValue("radiation_restore") + restoreRadiation) * dt;
    bleeding = std::max(0.0f, bleeding - (BoostValue("bleeding_restore") + restoreBleeding) * dt);

    // Wounds and radiation (UpdateHealth / UpdateRadiation).
    deltaHealth -= bleeding * bleedingV * dt;
    if (radiation > 0.0f)
    {
        radiation -= radiationV * dt;
        deltaHealth -= radiationHealthV * radiation * dt;
    }
    psyHealth = Clamp01(psyHealth + psyHealthV * dt);
    alcohol = Clamp01(alcohol + alcoholV * dt);

    health = Clamp01(health + deltaHealth);
    radiation = Clamp01(radiation);
    power = std::clamp(power, 0.0f, maxPower);

    for (auto it = boosters.begin(); it != boosters.end();)
    {
        it->time -= realDt;
        it = it->time <= 0.0f ? boosters.erase(it) : it + 1;
    }

    if (power < cantWalkBegin)
        cantWalk = true;
    else if (power > cantWalkEnd)
        cantWalk = false;
    if (power < cantSprintBegin)
        cantSprint = true;
    else if (power > cantSprintEnd)
        cantSprint = false;
    if (power < limpingBegin)
        limping = true;
    else if (power > limpingEnd)
        limping = false;
}

// --- Actor -------------------------------------------------------------------------------------

Actor::Actor() = default;
Actor::~Actor() = default;

void Actor::NewGame(const ItemCatalogue& catalogue, const std::function<bool(const std::string&, std::string&)>& readConfig)
{
    inventory.Clear();
    inventory.SetCatalogue(&catalogue);
    condition = ActorCondition();
    quickSlots = QuickSlots();
    inventory.maxBelt = static_cast<int>(catalogue.Float("inventory", "max_belt", 5.0f));
    inventory.maxWeight = catalogue.Float("inventory", "max_weight", 50.0f);
    const std::string conditionSection = catalogue.String("actor", "condition_sect", "actor_condition");
    condition.Load(catalogue, conditionSection);
    money = static_cast<int>(catalogue.Float("actor", "money", 0.0f));

    // The actor's specific_character (gameplay\character_desc_general.xml in all three games).
    std::string supplies;
    for (const char* file : {"gameplay/character_desc_general.xml", "gameplay/character_desc_escape.xml"})
    {
        std::string text;
        if (!readConfig || !readConfig(file, text))
            continue;
        const std::unique_ptr<ui::XmlNode> root = ui::ParseXml(text);
        if (!root)
            continue;
        for (const auto& node : root->children)
        {
            const std::string* id = node->Attribute("id");
            if (node->name != "specific_character" || !id || *id != "actor")
                continue;
            if (const ui::XmlNode* n = node->Child("name"))
                name = n->text;
            if (const ui::XmlNode* n = node->Child("icon"))
                icon = n->text;
            if (const ui::XmlNode* n = node->Child("community"))
                community = n->text;
            if (const ui::XmlNode* n = node->Child("rank"))
                rank = std::atoi(n->text.c_str());
            if (const ui::XmlNode* n = node->Child("reputation"))
                reputation = std::atoi(n->text.c_str());
            if (const ui::XmlNode* n = node->Child("money"))
                if (const std::string* min = n->Attribute("min"))
                    money = std::atoi(min->c_str());
            if (const ui::XmlNode* n = node->Child("supplies"))
                supplies = n->text;
            break;
        }
        if (!supplies.empty())
            break;
    }

    // spawn_supplies: "[spawn] \n section [= count[, cond=x, ...]] \n ..." (the \n written out).
    std::string text;
    for (std::size_t i = 0; i < supplies.size(); ++i)
    {
        if (supplies[i] == '\\' && i + 1 < supplies.size() && supplies[i + 1] == 'n')
        {
            text += '\n';
            ++i;
        }
        else
            text += supplies[i];
    }
    std::istringstream lines(text);
    std::string line;
    while (std::getline(lines, line))
    {
        line = Trim(line.substr(0, line.find(';')));
        if (line.empty() || line[0] == '[')
            continue;
        std::string section = line, value;
        if (const auto eq = line.find('='); eq != std::string::npos)
        {
            section = Trim(line.substr(0, eq));
            value = Trim(line.substr(eq + 1));
        }
        int count = 1;
        float cond = 1.0f;
        if (!value.empty())
        {
            const uint32_t n = ItemCount(value);
            for (uint32_t k = 0; k < n; ++k)
            {
                const std::string part = GetItem(value, k);
                if (part.rfind("cond=", 0) == 0)
                    cond = static_cast<float>(std::atof(part.c_str() + 5));
                else if (!part.empty() && (std::isdigit(static_cast<unsigned char>(part[0])) != 0))
                    count = std::max(1, std::atoi(part.c_str()));
            }
        }
        for (int c = 0; c < count; ++c)
            if (Item* item = inventory.Add(section))
                item->condition = cond;
    }
    // The quick slots start with the first medicine and food carried (as a new game shows them).
    int q = 0;
    for (Item* i : inventory.All())
        if (i->info && i->info->kind == ItemKind::Eatable && q < 4 &&
            std::find(quickSlots.begin(), quickSlots.end(), i->section) == quickSlots.end())
            quickSlots[static_cast<std::size_t>(q++)] = i->section;
}

float Actor::MaxCarryWeight() const
{
    float w = condition.maxWalkWeight + condition.BoostValue("max_weight");
    if (const Item* outfit = inventory.ItemFromSlot(OUTFIT_SLOT); outfit && outfit->info)
        w += outfit->info->additionalWeight;
    for (const Item* a : inventory.Belt())
        if (a->info)
            w += a->info->additionalWeight;
    return w;
}

float Actor::BeltProperty(const std::string& property) const
{
    float v = 0.0f;
    for (const Item* a : inventory.Belt())
        if (a->info)
            v += a->info->Property(property);
    return v;
}

void Actor::Update(float gameSeconds, float realSeconds, const Motion& motion)
{
    const bool wasDead = condition.IsDead();
    condition.Update(gameSeconds, realSeconds, motion, inventory.TotalWeight(), MaxCarryWeight(), BeltProperty("health_restore_speed"),
        BeltProperty("radiation_restore_speed"), BeltProperty("power_restore_speed"), BeltProperty("bleeding_restore_speed"),
        BeltProperty("satiety_restore_speed"));
    justDied = !wasDead && condition.IsDead();
}

bool Actor::Use(Item* item)
{
    if (!item || !item->info || item->info->kind != ItemKind::Eatable || condition.IsDead())
        return false;
    condition.Eat(*item->info);
    if (onItemEvent)
        onItemEvent(*item, "use");
    if (--item->portions <= 0)
        inventory.Remove(item);
    return true;
}

Item* Actor::QuickSlotItem(int index) const
{
    if (index < 0 || index >= 4 || quickSlots[static_cast<std::size_t>(index)].empty())
        return nullptr;
    // The one with the fewest portions left first, as CoP picks.
    Item* best = nullptr;
    for (Item* i : inventory.All())
        if (i->section == quickSlots[static_cast<std::size_t>(index)] && (!best || i->portions < best->portions))
            best = i;
    return best;
}

void Actor::SelectSlot(int slot)
{
    if (slot == activeSlot || !inventory.ItemFromSlot(slot))
        activeSlot = NO_SLOT;
    else
        activeSlot = slot;
}

bool Actor::UseQuickSlot(int index) { return Use(QuickSlotItem(index)); }

bool Actor::Drop(Item* item)
{
    if (!item || (item->info && item->info->questItem))
        return false;
    if (onItemEvent)
        onItemEvent(*item, "drop");
    return inventory.Remove(item);
}

bool Actor::Reload(Item* weapon)
{
    if (!weapon || !weapon->info || weapon->info->kind != ItemKind::Weapon || weapon->info->ammoClasses.empty())
        return false;
    const int room = weapon->info->magSize - weapon->ammo;
    if (room <= 0)
        return false;
    const auto& classes = weapon->info->ammoClasses;
    int type = std::clamp(weapon->ammoType, 0, static_cast<int>(classes.size()) - 1);
    if (inventory.AmmoCount(classes[static_cast<std::size_t>(type)]) == 0)
        for (std::size_t i = 0; i < classes.size(); ++i)
            if (inventory.AmmoCount(classes[i]) > 0)
            {
                // Another type: what's in the magazine comes out first.
                if (weapon->ammo > 0)
                    Unload(weapon);
                type = static_cast<int>(i);
                break;
            }
    const int got = inventory.TakeAmmo(classes[static_cast<std::size_t>(type)], weapon->info->magSize - weapon->ammo);
    if (got <= 0)
        return false;
    weapon->ammoType = type;
    weapon->ammo += got;
    if (onItemEvent)
        onItemEvent(*weapon, "reload");
    return true;
}

bool Actor::Unload(Item* weapon)
{
    if (!weapon || !weapon->info || weapon->info->kind != ItemKind::Weapon || weapon->ammo <= 0 || weapon->info->ammoClasses.empty())
        return false;
    const auto& classes = weapon->info->ammoClasses;
    const int type = std::clamp(weapon->ammoType, 0, static_cast<int>(classes.size()) - 1);
    inventory.AddAmmo(classes[static_cast<std::size_t>(type)], weapon->ammo);
    weapon->ammo = 0;
    return true;
}

std::string Actor::ToJson() const
{
    std::ostringstream o;
    o.precision(9);
    const ActorCondition& c = condition;
    o << "{\"money\": " << money << ", \"activeSlot\": " << activeSlot << ", \"health\": " << c.health << ", \"power\": " << c.power << ", \"maxPower\": " << c.maxPower
      << ", \"radiation\": " << c.radiation << ", \"satiety\": " << c.satiety << ", \"bleeding\": " << c.bleeding
      << ", \"psyHealth\": " << c.psyHealth << ", \"alcohol\": " << c.alcohol << ",\n    \"boosters\": [";
    for (std::size_t i = 0; i < c.boosters.size(); ++i)
        o << (i ? ", " : "") << "{\"type\": \"" << JsonEscape(c.boosters[i].type) << "\", \"value\": " << c.boosters[i].value
          << ", \"time\": " << c.boosters[i].time << "}";
    o << "],\n    \"quickSlots\": [";
    for (std::size_t i = 0; i < quickSlots.size(); ++i)
        o << (i ? ", " : "") << "\"" << JsonEscape(quickSlots[i]) << "\"";
    o << "],\n    \"items\": [";
    bool first = true;
    for (const Item* i : inventory.All())
    {
        o << (first ? "\n      " : ",\n      ") << "{\"section\": \"" << JsonEscape(i->section) << "\", \"condition\": " << i->condition
          << ", \"ammo\": " << i->ammo << ", \"ammoType\": " << i->ammoType << ", \"portions\": " << i->portions << ", \"place\": \""
          << (i->place == Place::Slot ? "slot" : i->place == Place::Belt ? "belt" : "ruck") << "\", \"slot\": " << i->slot << "}";
        first = false;
    }
    o << "]}";
    return o.str();
}

bool Actor::FromJson(const std::string& json, const ItemCatalogue& catalogue)
{
    const std::optional<JsonValue> root = ParseJson(json);
    if (!root || root->type != JsonValue::Type::Object)
        return false;
    inventory.Clear();
    inventory.SetCatalogue(&catalogue);
    money = static_cast<int>(root->NumberOr("money", money));
    activeSlot = static_cast<int>(root->NumberOr("activeSlot", NO_SLOT));
    ActorCondition& c = condition;
    c.health = static_cast<float>(root->NumberOr("health", 1.0));
    c.power = static_cast<float>(root->NumberOr("power", 1.0));
    c.maxPower = static_cast<float>(root->NumberOr("maxPower", 1.0));
    c.radiation = static_cast<float>(root->NumberOr("radiation", 0.0));
    c.satiety = static_cast<float>(root->NumberOr("satiety", 1.0));
    c.bleeding = static_cast<float>(root->NumberOr("bleeding", 0.0));
    c.psyHealth = static_cast<float>(root->NumberOr("psyHealth", 1.0));
    c.alcohol = static_cast<float>(root->NumberOr("alcohol", 0.0));
    c.boosters.clear();
    if (const JsonValue* b = root->Find("boosters"); b && b->type == JsonValue::Type::Array)
        for (const JsonValue& v : b->array)
            c.boosters.push_back({v.StringOr("type"), static_cast<float>(v.NumberOr("value")), static_cast<float>(v.NumberOr("time"))});
    quickSlots = QuickSlots();
    if (const JsonValue* q = root->Find("quickSlots"); q && q->type == JsonValue::Type::Array)
        for (std::size_t i = 0; i < q->array.size() && i < quickSlots.size(); ++i)
            quickSlots[i] = q->array[i].string;
    std::vector<Item*> belt;
    if (const JsonValue* list = root->Find("items"); list && list->type == JsonValue::Type::Array)
        for (const JsonValue& v : list->array)
        {
            Item* item = inventory.Add(v.StringOr("section"), false);
            if (!item)
                continue;
            item->condition = static_cast<float>(v.NumberOr("condition", 1.0));
            item->ammo = static_cast<int>(v.NumberOr("ammo", item->ammo));
            item->ammoType = static_cast<int>(v.NumberOr("ammoType", 0));
            item->portions = static_cast<int>(v.NumberOr("portions", item->portions));
            const std::string place = v.StringOr("place", "ruck");
            if (place == "slot")
                inventory.ToSlot(item, static_cast<int>(v.NumberOr("slot", 0)));
            else if (place == "belt")
                belt.push_back(item);
        }
    for (Item* item : belt) // after the outfit, which makes the belt
        inventory.ToBelt(item);
    return true;
}
} // namespace noolith::game
