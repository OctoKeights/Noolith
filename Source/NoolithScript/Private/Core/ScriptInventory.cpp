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
#include "NoolithData/Ini.h"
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
            item->ammo = weapon->ammoElapsed;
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
