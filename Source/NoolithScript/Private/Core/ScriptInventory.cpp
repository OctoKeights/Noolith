// People's inventories for the scripts (OpenXRay xrGame: script_game_object_inventory_owner.cpp,
// CInventoryOwner, the GE_TRADE and GE_OWNERSHIP events): what someone carries is the simulation's
// item objects held by them (their children), each a level object for the scripts when one asks
// for it. The player's own inventory (NoolithData/Game/Actor.h) and the actor's children are kept
// as one set, so what the scripts give or take the player has or loses, and the other way round.
#include "Compiler.h"
#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Game/Trade.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiGame.h"
#include "ScriptCore.h"
#include "ScriptMath.h"
#include <algorithm>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <vector>

namespace noolith::script
{
namespace
{
constexpr uint16_t kInventoryActorId = 0;
constexpr uint16_t kNoItemOwner = 0xFFFF;

// The player's items and the actor's item objects, paired.
struct ActorItems
{
    std::map<uint32_t, uint16_t> serverOf; // the player's item -> the simulation's object
    std::map<uint16_t, uint32_t> itemOf;   // and back
    std::set<uint16_t> unknown;            // the actor's objects the player's inventory can't hold (no such item section)
    bool syncing = false;
    // Marks the scripts put on items: to be dropped by hand (mark_item_dropped), shown in the
    // hands or on the body (enable_attachable_item: a guitar, a harmonica).
    std::set<uint16_t> markedDropped, attached;
};

ActorItems& ActorItemsOf(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("actor_items");
    if (!kept)
        kept = std::make_shared<ActorItems>();
    return *static_cast<ActorItems*>(kept.get());
}

// The level object of an item someone carries, made when first asked for (X-Ray's are there
// while their owner is online); nullptr if the simulation has no such object.
GameObject* CarriedObject(Engine& engine, uint16_t id)
{
    if (GameObject* existing = engine.FindObject(id))
        return existing;
    ALifeSimulator* alife = engine.ALife();
    const ServerDynamicObject* item = alife ? alife->Object(id) : nullptr;
    if (!item)
        return nullptr;
    ObjectSpawn spawn;
    spawn.id = id;
    spawn.name = item->nameReplace;
    spawn.section = item->sectionName;
    spawn.clsid = item->clsid();
    spawn.position[0] = item->position.x;
    spawn.position[1] = item->position.y;
    spawn.position[2] = item->position.z;
    return engine.SpawnObject(spawn);
}

void FireItemCallback(Engine& engine, const char* name, uint16_t itemId)
{
    GameObject* actor = engine.FindObject(kInventoryActorId);
    const int callback = actor ? ScriptCallbackId(engine.State(), name) : -1;
    if (callback < 0 || !actor->HasCallback(callback))
        return;
    if (GameObject* item = CarriedObject(engine, itemId))
        actor->Callback(callback, item);
}

// The items someone carries, in the order they came.
std::vector<uint16_t> CarriedItems(Engine& engine, uint16_t owner)
{
    if (owner == kInventoryActorId)
        engine.SyncActorInventory();
    std::vector<uint16_t> items;
    ALifeSimulator* alife = engine.ALife();
    const ServerDynamicObject* holder = alife ? alife->Object(owner) : nullptr;
    if (!holder)
        return items;
    for (uint16_t id : holder->children)
        if (dynamic_cast<const ServerItem*>(alife->Object(id)))
            items.push_back(id);
    return items;
}

// iterate_inventory(function, object): function(object, item) for each item until one returns true.
void IterateInventory(GameObject* self, luabind::object function, luabind::object object)
{
    Engine& engine = self->GetEngine();
    for (uint16_t id : CarriedItems(engine, self->id()))
    {
        GameObject* item = CarriedObject(engine, id);
        if (!item)
            continue;
        try
        {
            const luabind::object stop = luabind::call_function<luabind::object>(function, object, item);
            if (stop.is_valid() && luabind::type(stop) == LUA_TBOOLEAN && luabind::object_cast<bool>(stop))
                return;
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, std::string("iterate_inventory of ") + self->name() + ": " + e.what());
            return;
        }
    }
}

// inventory_for_each(function): function(item) for each item.
void InventoryForEach(GameObject* self, luabind::object function)
{
    Engine& engine = self->GetEngine();
    for (uint16_t id : CarriedItems(engine, self->id()))
    {
        GameObject* item = CarriedObject(engine, id);
        if (!item)
            continue;
        try
        {
            luabind::call_function<void>(function, item);
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, std::string("inventory_for_each of ") + self->name() + ": " + e.what());
            return;
        }
    }
}

// object(section): the first item of that section; object(index): the item at that place.
GameObject* CarriedBySection(GameObject* self, const char* section)
{
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    if (!alife || !section)
        return nullptr;
    for (uint16_t id : CarriedItems(engine, self->id()))
        if (const ServerDynamicObject* item = alife->Object(id); item && item->sectionName == section)
            return CarriedObject(engine, id);
    return nullptr;
}
GameObject* CarriedByIndex(GameObject* self, int index)
{
    const std::vector<uint16_t> items = CarriedItems(self->GetEngine(), self->id());
    return index >= 0 && static_cast<size_t>(index) < items.size() ? CarriedObject(self->GetEngine(), items[static_cast<size_t>(index)]) : nullptr;
}
uint32_t CarriedCount(GameObject* self) { return static_cast<uint32_t>(CarriedItems(self->GetEngine(), self->id()).size()); }

// transfer_item(item, who): it leaves whoever holds it and is who's from then on.
void TransferItem(GameObject* self, GameObject* item, GameObject* forWho)
{
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    if (!item || !forWho)
    {
        engine.Log(LogLevel::Error, "cannot transfer NULL item");
        return;
    }
    ServerDynamicObject* object = alife ? alife->Object(item->id()) : nullptr;
    if (!dynamic_cast<ServerItem*>(object))
    {
        engine.Log(LogLevel::Error, "Cannot transfer not CInventoryItem item");
        return;
    }
    engine.SyncActorInventory();
    alife->MoveItem(object, forWho->id());
    engine.SyncActorInventory();
}

// drop_item(item): it leaves the inventory and lies where its owner stands.
void DropItem(GameObject* self, GameObject* item)
{
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    ServerDynamicObject* object = alife && item ? alife->Object(item->id()) : nullptr;
    if (!dynamic_cast<ServerItem*>(object))
    {
        engine.Log(LogLevel::Error, "CScriptGameObject::DropItem non inventory object !!!");
        return;
    }
    engine.SyncActorInventory();
    alife->MoveItem(object, kNoItemOwner);
    engine.SyncActorInventory();
}
void DropItemAndTeleport(GameObject* self, GameObject* item, const Fvector& position)
{
    DropItem(self, item);
    ALifeSimulator* alife = self->GetEngine().ALife();
    if (ServerDynamicObject* object = alife && item ? alife->Object(item->id()) : nullptr; object && object->parentId == kNoItemOwner)
        object->position = position;
}

// transfer_money(amount, who): from the one it's called on to who.
void TransferMoney(GameObject* self, int amount, GameObject* forWho)
{
    Engine& engine = self->GetEngine();
    if (!forWho)
    {
        engine.Log(LogLevel::Error, "cannot transfer money for NULL object");
        return;
    }
    const auto Wallet = [&](GameObject* who, int** playerMoney, ServerTraderAbstract** trader) {
        *playerMoney = nullptr;
        *trader = nullptr;
        if (who->id() == kInventoryActorId)
            if (game::Actor* player = engine.GameActor())
            {
                *playerMoney = &player->money;
                return true;
            }
        ALifeSimulator* alife = engine.ALife();
        *trader = alife ? dynamic_cast<ServerTraderAbstract*>(alife->Object(who->id())) : nullptr;
        return *trader != nullptr;
    };
    int* fromPlayer = nullptr;
    int* toPlayer = nullptr;
    ServerTraderAbstract* fromTrader = nullptr;
    ServerTraderAbstract* toTrader = nullptr;
    if (!Wallet(self, &fromPlayer, &fromTrader) || !Wallet(forWho, &toPlayer, &toTrader))
    {
        engine.Log(LogLevel::Error, "TransferMoney: the object is not an inventory owner");
        return;
    }
    const int has = fromPlayer ? *fromPlayer : static_cast<int>(fromTrader->money);
    if (has - amount < 0)
    {
        engine.Log(LogLevel::Error, std::string("Character does not have enought money: ") + self->name());
        return;
    }
    if (fromPlayer)
        *fromPlayer -= amount;
    else
        fromTrader->money = static_cast<uint32_t>(has - amount);
    if (toPlayer)
        *toPlayer += amount;
    else
        toTrader->money = static_cast<uint32_t>(static_cast<int>(toTrader->money) + amount);
}

// The player's item an object of the actor's stands for; nullptr for anyone else's.
game::Item* PlayerItem(Engine& engine, uint16_t itemId)
{
    game::Actor* player = engine.GameActor();
    ActorItems& items = ActorItemsOf(engine);
    const auto found = items.itemOf.find(itemId);
    return player && found != items.itemOf.end() ? player->inventory.Find(found->second) : nullptr;
}
GameObject* PlayerItemObject(Engine& engine, const game::Item* item)
{
    if (!item)
        return nullptr;
    ActorItems& items = ActorItemsOf(engine);
    const auto found = items.serverOf.find(item->id);
    return found != items.serverOf.end() ? CarriedObject(engine, found->second) : nullptr;
}

// item_in_slot, active_item, active_slot, activate_slot: the actor's, from the player's inventory.
// (People's slots and the weapon in their hands come with their combat.)
GameObject* ItemInSlot(GameObject* self, int slot)
{
    Engine& engine = self->GetEngine();
    game::Actor* player = self->id() == kInventoryActorId ? engine.GameActor() : nullptr;
    if (!player)
        return nullptr;
    engine.SyncActorInventory();
    return PlayerItemObject(engine, player->inventory.ItemFromSlot(slot));
}
GameObject* ActiveItem(GameObject* self)
{
    Engine& engine = self->GetEngine();
    game::Actor* player = self->id() == kInventoryActorId ? engine.GameActor() : nullptr;
    if (!player)
        return nullptr;
    engine.SyncActorInventory();
    return PlayerItemObject(engine, player->ActiveItem());
}
uint32_t InventoryActiveSlot(GameObject* self)
{
    const game::Actor* player = self->id() == kInventoryActorId ? self->GetEngine().GameActor() : nullptr;
    if (!player)
        return self->person.activeSlot; // a person's, as their scripts set it
    return player->activeSlot != game::NO_SLOT ? static_cast<uint32_t>(player->activeSlot) : 0xFFFFFFFFu; // NO_ACTIVE_SLOT
}
void InventoryActivateSlot(GameObject* self, uint32_t slot)
{
    game::Actor* player = self->id() == kInventoryActorId ? self->GetEngine().GameActor() : nullptr;
    if (!player)
    {
        self->person.activeSlot = slot;
        return;
    }
    player->activeSlot = slot < static_cast<uint32_t>(game::SLOT_COUNT) && player->inventory.ItemFromSlot(static_cast<int>(slot))
                             ? static_cast<int>(slot) : game::NO_SLOT;
}

// An item's owner (parent), its condition, and eating it.
GameObject* ItemParent(GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerDynamicObject* object = alife ? alife->Object(self->id()) : nullptr;
    return object && object->parentId != kNoItemOwner ? self->GetEngine().FindObject(object->parentId) : nullptr;
}
float ItemCondition(GameObject* self)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerItem* item = alife ? dynamic_cast<const ServerItem*>(alife->Object(self->id())) : nullptr;
    if (const game::Item* carried = PlayerItem(self->GetEngine(), self->id()))
        return carried->condition;
    return item ? item->condition : 1.0f;
}
void SetItemCondition(GameObject* self, float condition)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    condition = std::clamp(condition, 0.0f, 1.0f);
    if (ServerItem* item = alife ? dynamic_cast<ServerItem*>(alife->Object(self->id())) : nullptr)
        item->condition = condition;
    if (game::Item* carried = PlayerItem(self->GetEngine(), self->id()))
        carried->condition = condition;
}
// mark_item_dropped / marked_dropped (CInventoryItem's drop-by-hand flag), and an item's
// enable_attachable_item / attachable_item_enabled (shown attached to its owner; drawing it comes
// with the people's animations).
void MarkItemDropped(GameObject* self, GameObject* item)
{
    if (item)
        ActorItemsOf(self->GetEngine()).markedDropped.insert(item->id());
}
bool MarkedDropped(GameObject* self, GameObject* item)
{
    return item && ActorItemsOf(self->GetEngine()).markedDropped.count(item->id()) != 0;
}
void EnableAttachableItem(GameObject* self, bool enable)
{
    std::set<uint16_t>& attached = ActorItemsOf(self->GetEngine()).attached;
    if (enable)
        attached.insert(self->id());
    else
        attached.erase(self->id());
}
bool AttachableItemEnabled(GameObject* self) { return ActorItemsOf(self->GetEngine()).attached.count(self->id()) != 0; }

void EatItem(GameObject* self, GameObject* item)
{
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    if (!alife || !item)
        return;
    if (self->id() == kInventoryActorId)
    {
        engine.SyncActorInventory();
        game::Actor* player = engine.GameActor();
        if (game::Item* carried = PlayerItem(engine, item->id()); player && carried)
            player->Use(carried);
        engine.SyncActorInventory();
        return;
    }
    // Someone else's is simply gone (its effect on them comes with their condition).
    if (ServerDynamicObject* object = alife->Object(item->id()); object && object->parentId == self->id())
        alife->Release(object);
}
} // namespace

void Engine::SyncActorInventory()
{
    ALifeSimulator* simulator = ALife();
    game::Actor* player = GameActor();
    ServerDynamicObject* actor = simulator ? simulator->Object(kInventoryActorId) : nullptr;
    ActorItems& items = ActorItemsOf(*this);
    if (!player || !actor || items.syncing)
        return;
    items.syncing = true;
    std::vector<uint16_t> taken, lost;

    // What the player has that the simulation doesn't know yet (the new game's supplies, something picked up).
    for (game::Item* item : player->inventory.All())
    {
        if (items.serverOf.count(item->id))
            continue;
        ServerDynamicObject* object = simulator->SpawnItem(item->section, actor->position, actor->levelVertexId, actor->gameVertexId, kInventoryActorId, true);
        if (!object)
        {
            items.serverOf[item->id] = kNoItemOwner; // no object for it: not asked again
            continue;
        }
        if (ServerItem* carried = dynamic_cast<ServerItem*>(object))
            carried->condition = item->condition;
        if (ServerItemWeapon* weapon = dynamic_cast<ServerItemWeapon*>(object))
            weapon->ammoElapsed = static_cast<uint16_t>(std::max(item->ammo, 0));
        if (ServerItemAmmo* ammo = dynamic_cast<ServerItemAmmo*>(object))
            ammo->ammoLeft = static_cast<uint16_t>(std::max(item->ammo, 0));
        items.serverOf[item->id] = object->id;
        items.itemOf[object->id] = item->id;
        taken.push_back(object->id);
    }

    // Pairs one side of which is gone.
    const std::map<uint32_t, uint16_t> pairs = items.serverOf;
    for (const auto& [itemId, objectId] : pairs)
    {
        if (objectId == kNoItemOwner)
        {
            if (!player->inventory.Find(itemId))
                items.serverOf.erase(itemId);
            continue;
        }
        game::Item* item = player->inventory.Find(itemId);
        ServerDynamicObject* object = simulator->Object(objectId);
        const bool held = object && object->parentId == kInventoryActorId;
        if (item && held)
            continue;
        if (item)
        {
            // The scripts took it away: released it, or gave it to someone (who has it now).
            player->inventory.Remove(item);
            if (object)
                lost.push_back(objectId);
        }
        else if (held)
            simulator->Release(object); // the player used it up or dropped it
        items.serverOf.erase(itemId);
        items.itemOf.erase(objectId);
    }

    // What the scripts gave the actor that the player doesn't have yet.
    const std::vector<uint16_t> children = actor->children;
    for (uint16_t id : children)
    {
        const ServerItem* object = dynamic_cast<const ServerItem*>(simulator->Object(id));
        if (!object || items.itemOf.count(id) || items.unknown.count(id))
            continue;
        game::Item* item = player->inventory.Add(object->sectionName, true);
        if (!item)
        {
            items.unknown.insert(id);
            continue;
        }
        item->condition = object->condition;
        if (const ServerItemWeapon* weapon = dynamic_cast<const ServerItemWeapon*>(object))
        {
            item->ammo = weapon->ammoElapsed;
            item->addons = weapon->addonFlags;
        }
        if (const ServerItemAmmo* ammo = dynamic_cast<const ServerItemAmmo*>(object); ammo && ammo->ammoLeft > 0)
            item->ammo = ammo->ammoLeft;
        items.serverOf[item->id] = id;
        items.itemOf[id] = item->id;
        taken.push_back(id);
    }
    for (auto it = items.unknown.begin(); it != items.unknown.end();)
        it = simulator->Object(*it) ? std::next(it) : items.unknown.erase(it);
    items.syncing = false;

    // The actor's item callbacks (CActor's on_item_take and on_item_drop), once the two agree.
    for (uint16_t id : taken)
        FireItemCallback(*this, "on_item_take", id);
    for (uint16_t id : lost)
        FireItemCallback(*this, "on_item_drop", id);
}

namespace
{
// A body's or a box's things for the search window: the simulation's item objects they hold,
// each shown as an item of the library (its section's, with the object's condition and rounds),
// and moved between them and the actor as move_item_from_to does.
class HeldThings : public ui::SearchPartner
{
public:
    HeldThings(Engine& inEngine, uint16_t inOwner) : engine(inEngine), owner(inOwner) {}
    uint16_t Owner() const { return owner; }
    bool canTake = true; // deadbody_can_take_status, a box's can_take

    std::vector<game::Item*> Items() override
    {
        // The items they hold now; the ones shown before stay the same items.
        ALifeSimulator* alife = engine.ALife();
        const game::Actor* player = engine.GameActor();
        const game::ItemCatalogue* catalogue = player ? player->inventory.Catalogue() : nullptr;
        std::vector<game::Item*> out;
        std::map<uint16_t, std::unique_ptr<game::Item>> now;
        if (alife && catalogue)
            for (uint16_t id : CarriedItems(engine, owner))
            {
                const ServerItem* object = dynamic_cast<const ServerItem*>(alife->Object(id));
                // What has no place in an inventory's grid isn't shown (CInventory::AddAvailableItems
                // leaves out what can't be taken).
                const game::ItemInfo* info = object ? catalogue->Get(object->sectionName) : nullptr;
                if (!info)
                    continue;
                std::unique_ptr<game::Item>& item = now[id];
                if (auto kept = shown.find(id); kept != shown.end())
                    item = std::move(kept->second);
                else
                {
                    item = std::make_unique<game::Item>();
                    item->id = 0x80000000u | id; // not one of the player's item ids
                    item->section = object->sectionName;
                    item->info = info;
                }
                item->condition = object->condition;
                if (const ServerItemWeapon* weapon = dynamic_cast<const ServerItemWeapon*>(object))
                {
                    item->ammo = weapon->ammoElapsed;
                    item->addons = weapon->addonFlags;
                }
                if (const ServerItemAmmo* ammo = dynamic_cast<const ServerItemAmmo*>(object))
                    item->ammo = ammo->ammoLeft;
                out.push_back(item.get());
            }
        shown = std::move(now);
        return out;
    }

    void Take(game::Item* item) override
    {
        ALifeSimulator* alife = engine.ALife();
        for (const auto& [id, held] : shown)
            if (held.get() == item)
            {
                if (ServerDynamicObject* object = alife ? alife->Object(id) : nullptr)
                {
                    engine.SyncActorInventory();
                    alife->MoveItem(object, kInventoryActorId);
                    engine.SyncActorInventory();
                }
                return;
            }
    }

    bool Give(game::Item* item) override
    {
        ALifeSimulator* alife = engine.ALife();
        if (!canTake || !alife || !item)
            return false;
        engine.SyncActorInventory();
        const ActorItems& items = ActorItemsOf(engine);
        const auto found = items.serverOf.find(item->id);
        ServerDynamicObject* object = found != items.serverOf.end() && found->second != kNoItemOwner ? alife->Object(found->second) : nullptr;
        if (!object)
            return false;
        alife->MoveItem(object, owner);
        engine.SyncActorInventory();
        return true;
    }

private:
    Engine& engine;
    uint16_t owner;
    std::map<uint16_t, std::unique_ptr<game::Item>> shown; // by the item object's id
};

std::shared_ptr<void>& SearchSlot(Engine& engine) { return engine.Singleton("search"); }

// A trader for the trade window: the item objects they hold and sell, shown as the library's
// items; their money; prices as CTrade::GetItemPrice works them out from their trading terms, the
// attitude to the actor and the scripts' discounts; the deal as CTrade::TransferItem makes it.
class TraderThings : public ui::TradePartner
{
public:
    TraderThings(Engine& inEngine, uint16_t inOwner) : engine(inEngine), owner(inOwner) { ReadDiscounts(); }
    uint16_t Owner() const { return owner; }
    bool infiniteMoney = false;
    float maxWeight = 0.0f;

    std::vector<game::Item*> Items() override
    {
        ALifeSimulator* alife = engine.ALife();
        const game::Actor* player = engine.GameActor();
        const game::ItemCatalogue* catalogue = player ? player->inventory.Catalogue() : nullptr;
        const game::TradeParameters* terms = engine.TradeTermsOfTrader(owner);
        std::vector<game::Item*> out;
        std::map<uint16_t, std::unique_ptr<game::Item>> now;
        carried = 0.0f;
        if (alife && catalogue)
            for (uint16_t id : CarriedItems(engine, owner))
            {
                const ServerItem* object = dynamic_cast<const ServerItem*>(alife->Object(id));
                const game::ItemInfo* info = object ? catalogue->Get(object->sectionName) : nullptr;
                if (!info)
                    continue;
                std::unique_ptr<game::Item> item;
                if (auto kept = shown.find(id); kept != shown.end())
                    item = std::move(kept->second);
                else if (auto kept = hidden.find(id); kept != hidden.end())
                    item = std::move(kept->second);
                else
                {
                    item = std::make_unique<game::Item>();
                    item->id = 0x80000000u | id;
                    item->section = object->sectionName;
                    item->info = info;
                }
                item->condition = object->condition;
                if (const ServerItemWeapon* weapon = dynamic_cast<const ServerItemWeapon*>(object))
                {
                    item->ammo = weapon->ammoElapsed;
                    item->addons = weapon->addonFlags;
                }
                if (const ServerItemAmmo* ammo = dynamic_cast<const ServerItemAmmo*>(object))
                    item->ammo = ammo->ammoLeft;
                carried += item->Weight();
                // CInventoryItem::CanTrade for theirs: they sell its kind (AllowItemToTrade), it can
                // be traded and isn't a quest item; show_condition hides the rest of what they hold.
                const bool offered = terms && terms->Enabled(game::TradeParameters::Action::Sell, info->section) && terms->Shown(info->section) && CanTrade(*info);
                if (offered)
                    out.push_back(item.get());
                now[id] = std::move(item);
                offeredNow[id] = offered;
            }
        shown.clear();
        hidden.clear();
        for (auto& [id, item] : now)
            (offeredNow[id] ? shown : hidden)[id] = std::move(item);
        offeredNow.clear();
        return out;
    }

    int Money() override
    {
        const ALifeSimulator* alife = engine.ALife();
        const ServerTraderAbstract* trader = alife ? dynamic_cast<const ServerTraderAbstract*>(alife->Object(owner)) : nullptr;
        return infiniteMoney || !trader ? -1 : static_cast<int>(trader->money);
    }

    int Price(const game::Item* item, bool theyBuy) override
    {
        ALifeSimulator* alife = engine.ALife();
        const game::TradeParameters* terms = engine.TradeTermsOfTrader(owner);
        if (!alife || !terms || !item || !item->info)
            return 0;
        return game::TradePrice(*terms, theyBuy ? game::TradeParameters::Action::Buy : game::TradeParameters::Action::Sell, item->section, item->Cost(),
            item->condition, alife->GeneralGoodwill(owner, kInventoryActorId), theyBuy ? buyDiscount : sellDiscount);
    }

    bool Buys(const game::Item* item) override
    {
        const game::TradeParameters* terms = engine.TradeTermsOfTrader(owner);
        return terms && item && item->info && CanTrade(*item->info) && terms->Enabled(game::TradeParameters::Action::Buy, item->section) &&
               item->condition >= TraderBuyConditionFactor(engine, owner);
    }

    float Weight() override { return carried; }
    float MaxWeight() override { return maxWeight; }

    void Perform(const std::vector<game::Item*>& fromActor, const std::vector<game::Item*>& toActor, int actorGets, int actorPays) override
    {
        ALifeSimulator* alife = engine.ALife();
        game::Actor* player = engine.GameActor();
        ServerTraderAbstract* trader = alife ? dynamic_cast<ServerTraderAbstract*>(alife->Object(owner)) : nullptr;
        if (!alife || !player || !trader)
            return;
        engine.SyncActorInventory();
        // What each thing goes for, and the objects, before anything moves.
        struct Moved
        {
            uint16_t object;
            int price;
            bool toTrader;
        };
        std::vector<Moved> moves;
        const ActorItems& paired = ActorItemsOf(engine);
        for (const game::Item* item : fromActor)
            if (const auto found = paired.serverOf.find(item->id); found != paired.serverOf.end() && found->second != kNoItemOwner)
                moves.push_back({found->second, Price(item, true), true});
        for (const game::Item* item : toActor)
            for (const auto& [id, held] : shown)
                if (held.get() == item)
                    moves.push_back({id, Price(item, false), false});
        for (const Moved& move : moves)
            if (ServerDynamicObject* object = alife->Object(move.object))
                alife->MoveItem(object, move.toTrader ? owner : kInventoryActorId);
        // CTrade::TransferItem's money; someone with money without end never has less (set_money).
        player->money += actorGets - actorPays;
        const long long theirs = static_cast<long long>(trader->money) - actorGets + actorPays;
        if (!infiniteMoney || theirs > static_cast<long long>(trader->money))
            trader->money = static_cast<uint32_t>(std::max(0LL, theirs));
        engine.SyncActorInventory();
        // The actor's trade callback for each thing (GameObject::eTradeSellBuyItem: the item,
        // whether the actor sold it, the money, the trader).
        GameObject* actor = engine.FindObject(kInventoryActorId);
        const int callback = actor ? ScriptCallbackId(engine.State(), "trade_sell_buy_item") : -1;
        if (callback >= 0 && actor->HasCallback(callback))
            for (const Moved& move : moves)
                if (GameObject* item = CarriedObject(engine, move.object))
                    actor->Callback(callback, item, move.toTrader, move.price, engine.FindObject(owner));
        ReadDiscounts();
    }

private:
    // can_trade of the item's section (FCanTrade), and not a quest item.
    bool CanTrade(const game::ItemInfo& info) const
    {
        if (info.questItem)
            return false;
        const Ini* system = engine.SystemIni();
        const std::string* line = system ? system->ReadString(info.section, "can_trade") : nullptr;
        return !line || Ini::IsBool(*line);
    }

    // trade_manager.get_buy_discount / get_sell_discount (the games' scripts; 1 where there's none).
    void ReadDiscounts()
    {
        auto read = [this](const char* function) {
            std::string error;
            std::vector<std::string> results;
            const std::string code = std::string("if trade_manager and trade_manager.") + function + " then return trade_manager." + function + "(" +
                                     std::to_string(owner) + ") end return 1";
            if (engine.RunString(code, error, &results) && !results.empty())
                return static_cast<float>(std::atof(results[0].c_str()));
            return 1.0f;
        };
        buyDiscount = read("get_buy_discount");
        sellDiscount = read("get_sell_discount");
    }

    Engine& engine;
    uint16_t owner;
    std::map<uint16_t, std::unique_ptr<game::Item>> shown, hidden; // by the item object's id: offered, and held but not offered
    std::map<uint16_t, bool> offeredNow;
    float carried = 0.0f;
    float buyDiscount = 1.0f, sellDiscount = 1.0f;
};

std::shared_ptr<void>& TradeSlot(Engine& engine) { return engine.Singleton("trade_window"); }
} // namespace

bool Engine::StartTrade(uint16_t partnerId)
{
    ALifeSimulator* simulator = ALife();
    ServerDynamicObject* object = simulator && partnerId != kInventoryActorId ? simulator->Object(partnerId) : nullptr;
    const ServerTraderAbstract* person = dynamic_cast<const ServerTraderAbstract*>(object);
    const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object);
    const GameObject* levelObject = FindObject(partnerId);
    // CInventoryOwner::IsTradeEnabled (the scripts' enable_trade), and alive.
    if (!person || !GameActor() || (creature && !creature->alive()) || (levelObject && !levelObject->tradeEnabled))
        return false;
    StopTrade();
    StopSearch();
    auto trader = std::make_shared<TraderThings>(*this, partnerId);
    const bool translate = HasUiContext();
    trader->name = translate ? UiContext().strings.Translate(person->characterName) : person->characterName;
    const int community = simulator->CommunityOf(partnerId);
    if (community >= 0)
        trader->community = simulator->CommunityTable().Name(community);
    trader->icon = person->characterIcon;
    const game::SpecificCharacter* character = simulator->Characters().Find(person->specificCharacter);
    if (character)
    {
        if (trader->icon.empty())
            trader->icon = character->icon;
        trader->infiniteMoney = character->moneyInfinite;
    }
    // CInventoryOwner::Load: the section's inv_max_weight, else the inventory's (a trader's
    // max_item_mass counts in tonnes, CAI_Trader::Load).
    if (const Ini* system = SystemIni())
    {
        auto number = [&](const std::string& section, const char* line, float fallback) {
            const std::string* text = system->ReadString(section, line);
            return text ? static_cast<float>(std::atof(text->c_str())) : fallback;
        };
        trader->maxWeight = number("inventory", "max_weight", 50.0f);
        trader->maxWeight = number(object->sectionName, "inv_max_weight", trader->maxWeight);
        if (dynamic_cast<const ServerTrader*>(object) && system->ReadString(object->sectionName, "max_item_mass"))
            trader->maxWeight = number(object->sectionName, "max_item_mass", 0.0f) * 1000.0f;
    }
    TradeSlot(*this) = trader;
    if (IsGameUiActive())
    {
        // DeInitTradeMode: the talk under it looks at its questions again (what was traded may open some).
        GameUi().onTradeClosed = [this] {
            TradeSlot(*this).reset();
            if (Talk().Active())
                Talk().NeedUpdateQuestions();
        };
        GameUi().ShowTrade(trader.get());
    }
    return true;
}

void Engine::StopTrade()
{
    if (!TradeSlot(*this))
        return;
    if (HasGameUi() && GameUi().IsTradeShown())
        GameUi().ShowInventory(false);
    if (HasGameUi() && GameUi().GetActorMenu())
        GameUi().GetActorMenu()->SetTrade(nullptr);
    TradeSlot(*this).reset();
}

ui::TradePartner* Engine::Trade()
{
    return static_cast<TraderThings*>(TradeSlot(*this).get());
}

std::string Engine::UseTipOf(uint16_t id)
{
    // CActor::shedule_Update: the usable object's tip text first, then by what it is.
    ALifeSimulator* simulator = ALife();
    const ServerDynamicObject* object = simulator && id != kInventoryActorId ? simulator->Object(id) : nullptr;
    if (!object)
        return {};
    const GameObject* level = FindObject(id);
    const ServerInventoryBox* box = dynamic_cast<const ServerInventoryBox*>(object);
    if (level && !level->tipText.empty() && !box)
        return level->tipText;
    if (box)
        return level && !level->tipText.empty() ? level->tipText : box->tipText;
    const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object);
    const ServerTraderAbstract* person = dynamic_cast<const ServerTraderAbstract*>(object);
    if (!creature)
        return {};
    if (creature->alive())
        return person && level && level->talkEnabled ? "character_use" : "";
    if (person)
        return person->deadBodyClosed ? "" : "dead_character_use"; // (a closed body's "dont_use" has no string)
    return {};
}

bool Engine::StartSearch(uint16_t partnerId)
{
    ALifeSimulator* simulator = ALife();
    ServerDynamicObject* object = simulator && partnerId != kInventoryActorId ? simulator->Object(partnerId) : nullptr;
    if (!object || !GameActor())
        return false;
    const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object);
    const ServerTraderAbstract* person = dynamic_cast<const ServerTraderAbstract*>(object);
    const bool box = dynamic_cast<const ServerInventoryBox*>(object) != nullptr;
    // CActor::ActorUse: a box; or someone dead whose body isn't closed (deadbody_closed_status).
    if (!box && !(creature && !creature->alive()))
        return false;
    if (person && person->deadBodyClosed)
        return false;
    StopSearch();
    auto things = std::make_shared<HeldThings>(*this, partnerId);
    things->person = person != nullptr;
    things->canTake = !person || person->deadBodyCanTake;
    if (person)
    {
        const bool translate = HasUiContext();
        things->name = translate ? UiContext().strings.Translate(person->characterName) : person->characterName;
        const int community = simulator->CommunityOf(partnerId);
        if (community >= 0)
            things->community = simulator->CommunityTable().Name(community);
        things->icon = person->characterIcon;
        if (things->icon.empty())
            if (const game::SpecificCharacter* character = simulator->Characters().Find(person->specificCharacter))
                things->icon = character->icon;
        // CUIActorMenu::InitDeadBodySearchMode: what a dead person knew, the actor knows now (not a monster's).
        if (const std::vector<std::string>* known = simulator->KnownInfos(partnerId))
        {
            const std::vector<std::string> infos = *known;
            for (const std::string& info : infos)
            {
                TransferInfoPortion(*this, kInventoryActorId, info.c_str(), true);
                simulator->DisableInfo(partnerId, info.c_str());
            }
        }
    }
    SearchSlot(*this) = things;
    // CUIGameSP::StartCarBody: the search window over the game.
    if (IsGameUiActive())
    {
        GameUi().onSearchClosed = [this] { SearchSlot(*this).reset(); };
        GameUi().ShowSearch(things.get());
    }
    return true;
}

void Engine::StopSearch()
{
    if (!SearchSlot(*this))
        return;
    if (HasGameUi() && GameUi().IsSearchShown())
        GameUi().ShowInventory(false);
    if (HasGameUi() && GameUi().GetActorMenu())
        GameUi().GetActorMenu()->SetSearch(nullptr);
    SearchSlot(*this).reset();
}

ui::SearchPartner* Engine::Search()
{
    return static_cast<HeldThings*>(SearchSlot(*this).get());
}

void Engine::DestroyItemObjectsOf(uint16_t owner)
{
    ActorItems& marks = ActorItemsOf(*this);
    ALifeSimulator* simulator = ALife();
    const ServerDynamicObject* holder = simulator ? simulator->Object(owner) : nullptr;
    if (!holder)
        return;
    const std::vector<uint16_t> children = holder->children;
    for (uint16_t id : children)
    {
        marks.attached.erase(id);
        if (GameObject* item = FindObject(id))
            DestroyObject(item);
    }
}

void ExportInventory(luabind::class_<GameObject>& gameObject)
{
    gameObject
        .def("iterate_inventory", &IterateInventory)
        .def("inventory_for_each", &InventoryForEach)
        .def("object", &CarriedBySection)
        .def("object", &CarriedByIndex)
        .def("object_count", &CarriedCount)
        .def("transfer_item", &TransferItem)
        .def("transfer_money", &TransferMoney)
        .def("drop_item", &DropItem)
        .def("drop_item_and_teleport", &DropItemAndTeleport)
        .def("item_in_slot", &ItemInSlot)
        .def("active_item", &ActiveItem)
        .def("active_slot", &InventoryActiveSlot)
        .def("activate_slot", &InventoryActivateSlot)
        .def("parent", &ItemParent)
        .def("condition", &ItemCondition)
        .def("set_condition", &SetItemCondition)
        .def("eat", &EatItem)
        .def("mark_item_dropped", &MarkItemDropped)
        .def("marked_dropped", &MarkedDropped)
        .def("enable_attachable_item", &EnableAttachableItem)
        .def("attachable_item_enabled", &AttachableItemEnabled);
}
} // namespace noolith::script
