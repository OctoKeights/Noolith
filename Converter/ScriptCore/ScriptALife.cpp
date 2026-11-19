// The A-Life simulator as the scripts see it (OpenXRay xrGame: alife_simulator_script.cpp,
// alife_simulator_base*.cpp, alife_update_manager.cpp, alife_surge_manager.cpp,
// alife_switch_manager.cpp, alife_schedule_registry.cpp): alife() with its object registry, a new
// game's objects from all.spawn, alife():create and release, the story objects, the info portions,
// switching online and offline around the actor and the scheduler's updates. The server entities
// themselves are in ServerObjects.cpp (exported in ScriptServerObjects.cpp).

#include "Compiler.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Game/AllSpawn.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "NoolithData/Ui/UiCore.h"
#include "ScriptCore.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <random>

namespace noolith::script
{
namespace
{
// CObjectFactory::register_classes: the engine's own server class of each class id (the ones a
// game's class registrator leaves to the engine), by the name the scripts know it by.
struct EngineServerClass
{
    const char* clsid;
    const char* luaClass;
};
const EngineServerClass kEngineServerClasses[] = {
    {"AF_BAST", "cse_alife_item_artefact"}, {"AF_BDROP", "cse_alife_item_artefact"}, {"AF_BGRAV", "cse_alife_item_artefact"},
    {"AF_CTA", "cse_alife_item_artefact"}, {"AF_DUMMY", "cse_alife_item_artefact"}, {"AF_EBALL", "cse_alife_item_artefact"},
    {"AF_FBALL", "cse_alife_item_artefact"}, {"AF_GALAN", "cse_alife_item_artefact"}, {"AF_GRAVI", "cse_alife_item_artefact"},
    {"AF_MBALL", "cse_alife_item_artefact"}, {"AF_NEEDL", "cse_alife_item_artefact"}, {"AF_RHAIR", "cse_alife_item_artefact"},
    {"AF_THORN", "cse_alife_item_artefact"}, {"AF_ZUDA", "cse_alife_item_artefact"}, {"ARTEFACT", "cse_alife_item_artefact"},
    {"SCRPTART", "cse_alife_item_artefact"},
    {"AI_BLOOD", "cse_alife_monster_base"}, {"AI_BOAR", "cse_alife_monster_base"}, {"AI_BURER", "cse_alife_monster_base"},
    {"AI_CAT", "cse_alife_monster_base"}, {"AI_CONTR", "cse_alife_monster_base"}, {"AI_DOG_B", "cse_alife_monster_base"},
    {"AI_DOG_P", "cse_alife_monster_base"}, {"AI_DOG_R", "cse_alife_monster_base"}, {"AI_FLESH", "cse_alife_monster_base"},
    {"AI_FRACT", "cse_alife_monster_base"}, {"AI_GIANT", "cse_alife_monster_base"}, {"AI_HIMER", "cse_alife_monster_base"},
    {"AI_POLTR", "cse_alife_monster_base"}, {"AI_SNORK", "cse_alife_monster_base"}, {"AI_TUSH", "cse_alife_monster_base"},
    {"AI_ZOM", "cse_alife_monster_base"}, {"AI_DOG_F", "cse_alife_monster_base"},
    {"AI_CROW", "cse_alife_creature_crow"}, {"AI_PHANT", "cse_alife_creature_abstract"},
    {"AI_STL", "cse_alife_human_stalker"}, {"AI_TRADE", "cse_alife_trader"}, {"O_ACTOR", "cse_alife_creature_actor"},
    {"AMMO", "cse_alife_item_ammo"}, {"A_M209", "cse_alife_item_ammo"}, {"A_OG7B", "cse_alife_item_ammo"}, {"A_VOG25", "cse_alife_item_ammo"},
    {"C_HLCPTR", "cse_alife_helicopter"},
    {"C_NIVA", "cse_alife_car"},
    {"D_ADVANC", "cse_alife_item_detector"}, {"D_ELITE", "cse_alife_item_detector"}, {"D_SCIENT", "cse_alife_item_detector"},
    {"D_SIMDET", "cse_alife_item_detector"}, {"D_FLARE", "cse_alife_item"}, {"D_PDA", "cse_alife_item_pda"},
    {"D_TORCH", "cse_alife_item_torch"}, {"TORCH_S", "cse_alife_item_torch"},
    {"EQU_EXO", "cse_alife_item_custom_outfit"}, {"EQU_MLTR", "cse_alife_item_custom_outfit"}, {"EQU_SCIE", "cse_alife_item_custom_outfit"},
    {"EQU_STLK", "cse_alife_item_custom_outfit"}, {"E_STLK", "cse_alife_item_custom_outfit"}, {"EQ_BAKPK", "cse_alife_item"},
    {"EQ_HLMET", "cse_alife_item_helmet"},
    {"G_F1", "cse_alife_item_grenade"}, {"G_RGD5", "cse_alife_item_grenade"},
    {"II_ANTIR", "cse_alife_item"}, {"II_ATTCH", "cse_alife_item"}, {"II_BANDG", "cse_alife_item"}, {"II_BOLT", "cse_alife_item_bolt"},
    {"II_BOTTL", "cse_alife_item"}, {"II_DOC", "cse_alife_item_document"}, {"II_EXPLO", "cse_alife_item_explosive"},
    {"II_FOOD", "cse_alife_item"}, {"II_MEDKI", "cse_alife_item"}, {"MP_PLBAG", "cse_alife_item"},
    {"LVLCHNGR", "cse_alife_level_changer"}, {"LVL_CHNG", "cse_alife_level_changer"},
    {"O_BRKBL", "cse_alife_object_breakable"}, {"O_CLMBL", "cse_alife_object_climable"},
    {"O_HLAMP", "cse_alife_object_hanging_lamp"}, {"SO_HLAMP", "cse_alife_object_hanging_lamp"},
    {"O_HLDR_E", "cse_alife_dynamic_object_visual"}, {"SCRPTOBJ", "cse_alife_dynamic_object_visual"},
    {"O_INVBOX", "cse_alife_inventory_box"}, {"O_PHYSIC", "cse_alife_object_physic"}, {"P_DSTRBL", "cse_alife_object_physic"},
    {"O_SEARCH", "cse_alife_dynamic_object_visual"}, {"P_SKELET", "cse_alife_dynamic_object_visual"},
    {"SCRIPTZN", "cse_alife_space_restrictor"}, {"SPACE_RS", "cse_alife_space_restrictor"}, {"SPC_RS_S", "cse_alife_space_restrictor"},
    {"Z_TEAMBS", "cse_alife_space_restrictor"}, {"SMRTZONE", "cse_alife_smart_zone"}, {"SMRTCOVR", "cse_smart_cover"},
    {"ON_OFF_G", "cse_alife_online_offline_group"},
    {"WP_AK74", "cse_alife_item_weapon_magazined_w_gl"}, {"WP_GROZA", "cse_alife_item_weapon_magazined_w_gl"},
    {"W_AK74", "cse_alife_item_weapon_magazined_w_gl"}, {"W_FN2000", "cse_alife_item_weapon_magazined_w_gl"},
    {"W_GROZA", "cse_alife_item_weapon_magazined_w_gl"}, {"W_WMAGGL", "cse_alife_item_weapon_magazined_w_gl"},
    {"WP_BM16", "cse_alife_item_weapon_shotgun"}, {"WP_RG6", "cse_alife_item_weapon_shotgun"}, {"WP_SHOTG", "cse_alife_item_weapon_shotgun"},
    {"W_BM16", "cse_alife_item_weapon_shotgun"}, {"W_RG6", "cse_alife_item_weapon_shotgun"}, {"W_SHOTGN", "cse_alife_item_weapon_shotgun"},
    {"WP_ASHTG", "cse_alife_item_weapon_auto_shotgun"},
    {"WP_KNIFE", "cse_alife_item_weapon"}, {"W_KNIFE", "cse_alife_item_weapon"},
    {"WP_BINOC", "cse_alife_item_weapon_magazined"}, {"WP_HPSA", "cse_alife_item_weapon_magazined"}, {"WP_LR300", "cse_alife_item_weapon_magazined"},
    {"WP_PM", "cse_alife_item_weapon_magazined"}, {"WP_RPG7", "cse_alife_item_weapon_magazined"}, {"WP_SVD", "cse_alife_item_weapon_magazined"},
    {"WP_SVU", "cse_alife_item_weapon_magazined"}, {"WP_USP45", "cse_alife_item_weapon_magazined"}, {"WP_VAL", "cse_alife_item_weapon_magazined"},
    {"WP_VINT", "cse_alife_item_weapon_magazined"}, {"WP_WALTH", "cse_alife_item_weapon_magazined"},
    {"W_BINOC", "cse_alife_item_weapon_magazined"}, {"W_FORT", "cse_alife_item_weapon_magazined"}, {"W_HPSA", "cse_alife_item_weapon_magazined"},
    {"W_LR300", "cse_alife_item_weapon_magazined"}, {"W_PM", "cse_alife_item_weapon_magazined"}, {"W_RPG7", "cse_alife_item_weapon_magazined"},
    {"W_SVD", "cse_alife_item_weapon_magazined"}, {"W_SVU", "cse_alife_item_weapon_magazined"}, {"W_USP45", "cse_alife_item_weapon_magazined"},
    {"W_VAL", "cse_alife_item_weapon_magazined"}, {"W_VINT", "cse_alife_item_weapon_magazined"}, {"W_WALTHR", "cse_alife_item_weapon_magazined"},
    {"W_WMAGAZ", "cse_alife_item_weapon_magazined"},
    {"WP_SCOPE", "cse_alife_item"}, {"WP_SILEN", "cse_alife_item"}, {"WP_GLAUN", "cse_alife_item"}, {"W_GLAUNC", "cse_alife_item"},
    {"W_SCOPE", "cse_alife_item"}, {"W_SILENC", "cse_alife_item"}, {"W_STMGUN", "cse_alife_dynamic_object_visual"},
    {"ZS_BFUZZ", "cse_zone_visual"}, {"Z_AMEBA", "cse_zone_visual"}, {"Z_BFUZZ", "cse_zone_visual"}, {"Z_RUSTYH", "cse_zone_visual"},
    {"ZS_GALAN", "cse_anomalous_zone"}, {"ZS_MBALD", "cse_anomalous_zone"}, {"ZS_MINCE", "cse_anomalous_zone"}, {"ZS_NGRAV", "cse_anomalous_zone"},
    {"ZS_RADIO", "cse_anomalous_zone"}, {"Z_ACIDF", "cse_anomalous_zone"}, {"Z_CFIRE", "cse_anomalous_zone"}, {"Z_DEAD", "cse_anomalous_zone"},
    {"Z_GALANT", "cse_anomalous_zone"}, {"Z_MBALD", "cse_anomalous_zone"}, {"Z_MINCER", "cse_anomalous_zone"}, {"Z_NOGRAV", "cse_anomalous_zone"},
    {"Z_RADIO", "cse_anomalous_zone"}, {"Z_TORRID", "cse_torrid_zone"}, {"Z_ZONE", "cse_custom_zone"},
};

constexpr uint16_t kSpawnVersion = 128; // SPAWN_VERSION of Call of Pripyat's xrServerEntities

std::string NameWithId(const std::string& section, uint16_t id)
{
    // CALifeSimulatorBase::spawn_item: the section with the id, four digits at least.
    std::string digits = std::to_string(id);
    while (digits.size() < 4)
        digits.insert(digits.begin(), '0');
    return section + digits;
}

float Distance(const Fvector& a, const Fvector& b)
{
    const float dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
    return std::sqrt(dx * dx + dy * dy + dz * dz);
}
} // namespace

ALifeSimulator::ALifeSimulator(Engine& inEngine) : engine(inEngine)
{
    std::unique_ptr<Ini> alife = engine.OpenConfig("alife.ltx");
    if (const std::string* distance = alife->ReadString("alife", "switch_distance"))
        switchDistance = static_cast<float>(std::atof(distance->c_str()));
    if (const std::string* factor = alife->ReadString("alife", "switch_factor"))
        switchFactor = static_cast<float>(std::atof(factor->c_str()));
    if (const std::string* count = alife->ReadString("alife", "objects_per_update"))
        objectsPerUpdate = static_cast<uint32_t>(std::max(1, std::atoi(count->c_str())));
    if (const std::string* factor = alife->ReadString("alife", "time_factor"))
        timeFactor = std::max(0.001f, static_cast<float>(std::atof(factor->c_str())));

    // What the server objects' constructors read.
    ServerConfig& config = CurrentServerConfig();
    config.system = engine.SystemIni();
    Engine* e = &engine;
    config.readConfig = [e](const std::string& file, std::string& text) {
        std::string path = file;
        std::replace(path.begin(), path.end(), '\\', '/');
        return e->GetHost().ReadFile(e->ConfigDir() + "/" + path, text);
    };
    config.vertexPosition = [e](uint16_t gameVertex, uint32_t levelVertex, Fvector& out) {
        out.set(0.0f, 0.0f, 0.0f);
        const ai::GameGraph* graph = e->Graphs().Game();
        if (!graph || !graph->ValidVertexId(gameVertex))
            return;
        const ai::GameGraph::Vertex& v = graph->Vertices()[gameVertex];
        const ai::GameGraph::Level* current = e->LevelName().empty() ? nullptr : graph->FindLevel(e->LevelName());
        if (current && current->id == v.levelId)
            if (const ai::LevelGraph* level = e->Graphs().Level(e->LevelName()); level && level->ValidVertexId(levelVertex))
            {
                float p[3];
                level->Position(levelVertex, p);
                out.set(p[0], p[1], p[2]);
                return;
            }
        out.set(v.levelPoint[0], v.levelPoint[1], v.levelPoint[2]);
    };
    usedIds.assign(0x10000, false);
    usedIds[0xFFFF] = true;
}

ALifeSimulator::~ALifeSimulator()
{
    // The objects go without their scripts being called (the scripts are going too).
    objects.clear();
    CurrentServerConfig().patrolPoint = nullptr;
}

uint16_t ALifeSimulator::NewId()
{
    // xrServer::PerformIDgen: the lowest free id.
    for (uint32_t id = 0; id < 0xFFFF; ++id)
        if (!usedIds[id])
        {
            usedIds[id] = true;
            return static_cast<uint16_t>(id);
        }
    return 0xFFFF;
}

void ALifeSimulator::FreeId(uint16_t id)
{
    if (id != 0xFFFF)
        usedIds[id] = false;
}

ServerDynamicObject* ALifeSimulator::Object(uint16_t id) const
{
    auto it = objects.find(id);
    return it == objects.end() ? nullptr : it->second.pointer;
}

ServerDynamicObject* ALifeSimulator::ObjectByName(const char* name) const
{
    for (const auto& [id, entry] : objects)
        if (entry.pointer->nameReplace == (name ? name : ""))
            return entry.pointer;
    return nullptr;
}

ServerDynamicObject* ALifeSimulator::StoryObject(uint32_t storyId) const
{
    auto it = stories.find(storyId);
    return it == stories.end() ? nullptr : Object(it->second);
}

uint16_t ALifeSimulator::SpawnIdOf(uint32_t spawnStoryId) const
{
    auto it = spawnStories.find(spawnStoryId);
    return it == spawnStories.end() ? 0xFFFF : it->second;
}

luabind::object ALifeSimulator::ScriptObject(uint16_t id) const
{
    auto it = objects.find(id);
    return it == objects.end() ? luabind::object() : it->second.script;
}

luabind::object ALifeSimulator::CreateEntity(const std::string& section)
{
    // CObjectFactory::server_object: the script server class registered for the section's class,
    // else the engine's class for it.
    Ini* ini = engine.SystemIni();
    const std::string* classText = ini ? ini->ReadString(section, "class") : nullptr;
    if (!classText)
    {
        engine.Log(LogLevel::Error, "alife: no class for section " + section);
        return luabind::object();
    }
    const uint64_t clsid = MakeClsid(*classText);
    luabind::object serverClass;
    std::string className;
    if (const ObjectFactory::Item* item = engine.Factory().Find(clsid); item && item->script && item->server.is_valid())
    {
        serverClass = item->server;
        className = item->serverClass;
    }
    else
    {
        const std::string text = ClsidText(clsid);
        for (const EngineServerClass& c : kEngineServerClasses)
            if (text == c.clsid)
            {
                serverClass = luabind::globals(engine.State())[c.luaClass];
                className = c.luaClass;
                break;
            }
    }
    if (!serverClass.is_valid() || luabind::type(serverClass) == LUA_TNIL)
    {
        engine.ReportMissing("server class of " + *classText);
        return luabind::object();
    }
    try
    {
        luabind::object instance = serverClass(section.c_str());
        ServerDynamicObject* object = luabind::object_cast_nothrow<ServerDynamicObject*>(instance, static_cast<ServerDynamicObject*>(nullptr));
        if (!object)
        {
            engine.Log(LogLevel::Error, "alife: " + className + " isn't a cse_alife_dynamic_object");
            return luabind::object();
        }
        object->scriptClsid = engine.Factory().ScriptClsid(clsid);
        object->classId = clsid;
        object->simulator = this;
        return instance;
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "alife: " + className + "(" + section + "): " + e.what());
        return luabind::object();
    }
}

void ALifeSimulator::Adopt(luabind::object instance, ServerDynamicObject* object)
{
    objects[object->id] = Entry{instance, object};
    if (object->id != 0xFFFF)
        usedIds[object->id] = true;
}

ServerDynamicObject* ALifeSimulator::Create(const std::string& section, uint16_t id, const std::string& nameReplace)
{
    luabind::object instance = CreateEntity(section);
    ServerDynamicObject* object =
        instance.is_valid() ? luabind::object_cast_nothrow<ServerDynamicObject*>(instance, static_cast<ServerDynamicObject*>(nullptr)) : nullptr;
    if (!object)
        return nullptr;
    object->id = id;
    object->nameReplace = nameReplace;
    object->version = kSpawnVersion;
    Adopt(instance, object);
    return object;
}

void ALifeSimulator::PlaceOnGraphs(ServerALifeObject* object) const
{
    if (!object || object->gameVertexId != ai::kInvalidGameVertex || engine.LevelName().empty())
        return;
    ai::AiGraphs& graphs = engine.Graphs();
    const float position[3] = {object->position.x, object->position.y, object->position.z};
    if (const ai::LevelGraph* level = graphs.Level(engine.LevelName()))
        object->levelVertexId = level->VertexNear(position);
    object->gameVertexId = graphs.GameVertexAt(engine.LevelName(), position);
}

void ALifeSimulator::Teleport(uint16_t id, const Fvector& position)
{
    ServerDynamicObject* object = Object(id);
    if (!object)
        return;
    object->position = position;
    const ai::LevelGraph* graph = engine.LevelName().empty() ? nullptr : engine.Graphs().Level(engine.LevelName());
    if (!graph)
        return;
    const float at[3] = {position.x, position.y, position.z};
    const uint32_t vertex = graph->VertexNear(at);
    if (graph->ValidVertexId(vertex))
    {
        object->levelVertexId = vertex;
        if (const ai::CrossTable* cross = engine.Graphs().Cross(engine.LevelName()))
            if (const uint16_t gv = cross->Vertex(vertex).gameVertex; gv != ai::kInvalidGameVertex)
                object->gameVertexId = gv;
    }
    auto it = onlineCreatures.find(id);
    if (it == onlineCreatures.end() || !it->second.placed)
        return; // placed where the server object is when it first walks
    const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object);
    it->second.walker.Place(*graph, at, creature ? creature->torso.x : 0.0f);
    it->second.targetVertex = 0xFFFFFFFFu;
    it->second.nextThink = onlineClock;
    const float* placed = it->second.walker.Position();
    object->position.set(placed[0], placed[1], placed[2]);
}

const char* ALifeSimulator::LevelName(int levelId) const
{
    const ai::GameGraph* graph = engine.Graphs().Game();
    const ai::GameGraph::Level* level = graph && levelId >= 0 && levelId < 256 ? graph->LevelById(static_cast<uint8_t>(levelId)) : nullptr;
    return level ? level->name.c_str() : "";
}

int ALifeSimulator::LevelId(const char* name) const
{
    const ai::GameGraph* graph = engine.Graphs().Game();
    const ai::GameGraph::Level* level = graph && name ? graph->FindLevel(name) : nullptr;
    return level ? level->id : 0xFF;
}

int ALifeSimulator::LevelOfVertex(uint16_t gameVertex) const
{
    const ai::GameGraph* graph = engine.Graphs().Game();
    if (!graph || gameVertex >= graph->VertexCount())
        return 0xFF;
    return graph->Vertices()[gameVertex].levelId;
}

void ALifeSimulator::RegisterObject(ServerDynamicObject* object)
{
    // CALifeSimulatorBase::register_object
    object->simulator = this;
    switchablesDirty = true;
    if (ServerTraderAbstract* trader = dynamic_cast<ServerTraderAbstract*>(object))
        ResolveSpecificCharacter(trader, object);
    object->on_before_register();
    if (object->storyId != 0xFFFFFFFFu)
        stories[object->storyId] = object->id;
    if (object->parentId != 0xFFFF)
        if (ServerDynamicObject* parent = Object(object->parentId))
            if (std::find(parent->children.begin(), parent->children.end(), object->id) == parent->children.end())
                parent->children.push_back(object->id);
    if (canRegister)
        object->on_register();
}

bool ALifeSimulator::Register(ServerDynamicObject* object)
{
    PlaceOnGraphs(object);
    try
    {
        RegisterObject(object);
        object->on_spawn();
        return true;
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The server object " + object->nameReplace + ": " + e.what());
        return false;
    }
}

bool ALifeSimulator::NewGame(const game::AllSpawn& spawn, std::string& error)
{
    // CALifeUpdateManager::new_game: the actor's id kept for it, the spawns made and registered
    // without on_register, then each object's on_register.
    usedIds[0] = true;
    std::mt19937 random(0x5EED);
    const std::vector<uint16_t> spawnIds = spawn.NewGameSpawns([&](float n) { return std::uniform_real_distribution<float>(0.0f, n)(random); });

    // Patrol points for the smart terrains' tasks.
    const std::map<std::string, game::PatrolPath>* patrols = &spawn.Patrols();
    CurrentServerConfig().patrolPoint = [patrols](const std::string& path, uint32_t point, uint16_t& gameVertex, uint32_t& levelVertex,
                                            Fvector& position) {
        auto it = patrols->find(path);
        if (it == patrols->end() || point >= it->second.points.size())
            return;
        const game::PatrolPoint& p = it->second.points[point];
        gameVertex = p.gameVertex;
        levelVertex = p.levelVertex;
        position.set(p.position[0], p.position[1], p.position[2]);
    };

    canRegister = false;
    int made = 0, failed = 0;
    for (uint16_t spawnId : spawnIds)
    {
        const game::AllSpawn::Spawn* s = spawn.Find(spawnId);
        if (!s)
            continue;
        const game::SpawnEntity& e = s->entity;
        luabind::object instance = CreateEntity(e.section);
        ServerDynamicObject* object =
            instance.is_valid() ? luabind::object_cast_nothrow<ServerDynamicObject*>(instance, static_cast<ServerDynamicObject*>(nullptr)) : nullptr;
        if (!object)
        {
            ++failed;
            continue;
        }
        // CSE_Abstract::Spawn_Read
        object->sectionName = e.section;
        object->nameReplace = e.name;
        object->rp = e.rp;
        object->position.set(e.position[0], e.position[1], e.position[2]);
        object->angle.set(e.angles[0], e.angles[1], e.angles[2]);
        object->respawnTime = e.respawnTime;
        object->parentId = e.parent;
        object->phantomId = e.phantom;
        object->spawnFlags = e.flags;
        object->version = e.version;
        object->scriptVersion = e.scriptVersion;
        object->clientData = e.clientData;
        object->spawnId = s->id;
        try
        {
            NetPacket state(e.state);
            object->STATE_Read(state, static_cast<uint16_t>(e.state.size() + 2));
            if (!e.update.empty())
            {
                NetPacket update(e.update);
                object->UPDATE_Read(update);
            }
        }
        catch (const std::exception& ex)
        {
            engine.Log(LogLevel::Error, "alife: " + e.name + " (" + e.section + "): " + ex.what());
            ++failed;
            continue;
        }
        if (object->spawnStoryId != 0xFFFFFFFFu)
            spawnStories[object->spawnStoryId] = s->id;
        object->id = dynamic_cast<ServerCreatureActor*>(object) && !Object(0) ? 0 : NewId();
        Adopt(instance, object);
        try
        {
            RegisterObject(object);
            SpawnSupplies(object);
        }
        catch (const std::exception& ex)
        {
            engine.Log(LogLevel::Error, "alife: registering " + e.name + ": " + ex.what());
        }
        ++made;
    }
    canRegister = true;

    std::vector<uint16_t> ids;
    for (const auto& [id, entry] : objects)
        ids.push_back(id);
    for (uint16_t id : ids)
        if (ServerDynamicObject* object = Object(id))
        {
            try
            {
                object->on_register();
            }
            catch (const std::exception& ex)
            {
                engine.Log(LogLevel::Error, "The server object " + object->nameReplace + ": " + ex.what());
            }
        }
    spawned = made > 0;
    if (!spawned)
        error = "no object of all.spawn could be made";
    engine.Log(LogLevel::Info, "alife: a new game with " + std::to_string(objects.size()) + " objects" +
        (failed ? " (" + std::to_string(failed) + " left out)" : std::string()));
    return spawned;
}

void ALifeSimulator::SpawnSuppliesFrom(ServerDynamicObject* object, const std::string& iniText)
{
    // CSE_ALifeObject::spawn_supplies(ini_string): "[spawn]" lines "section = count, scope,
    // silencer, launcher, prob=0.5, cond=0.8".
    if (iniText.empty() || iniText.find("spawn") == std::string::npos)
        return;
    const std::unique_ptr<Ini> ini = engine.ParseConfig(iniText);
    Ini* system = engine.SystemIni();
    if (!ini || !system || !ini->SectionExist("spawn"))
        return;
    const uint16_t owner = object->id;
    for (int k = 0, lines = static_cast<int>(ini->LineCount("spawn")); k < lines; ++k)
    {
        const Ini::Item* line = nullptr;
        if (!ini->ReadLine("spawn", k, line) || !line || line->name.empty() || !system->SectionExist(line->name))
            continue;
        const std::string& value = line->value;
        int count = std::atoi(GetItem(value, 0).c_str());
        if (count <= 0)
            count = 1;
        float probability = 1.0f, condition = 1.0f;
        if (const size_t at = value.find("prob="); at != std::string::npos)
            probability = static_cast<float>(std::atof(value.c_str() + at + 5));
        if (const size_t at = value.find("cond="); at != std::string::npos)
            condition = static_cast<float>(std::atof(value.c_str() + at + 5));
        const bool scope = value.find("scope") != std::string::npos, silencer = value.find("silencer") != std::string::npos,
                   launcher = value.find("launcher") != std::string::npos;
        for (int i = 0; i < count; ++i)
        {
            randomState = randomState * 1664525u + 1013904223u;
            if (static_cast<float>((randomState >> 8) & 0xFFFFu) / 65536.0f >= probability)
                continue;
            // (The owner may be gone by now only if a script released it from an item's on_register.)
            const ServerDynamicObject* holder = Object(owner);
            if (!holder)
                return;
            ServerDynamicObject* item = SpawnItem(line->name, holder->position, holder->levelVertexId, holder->gameVertexId, owner, true);
            if (ServerItemWeapon* weapon = dynamic_cast<ServerItemWeapon*>(item))
            {
                // eWeaponAddonScope 1, eWeaponAddonGrenadeLauncher 2, eWeaponAddonSilencer 4.
                // (X-Ray sets them only on weapons the addon attaches to; a fixed or missing one ignores the flag.)
                weapon->addonFlags = static_cast<uint8_t>((scope ? 1 : 0) | (launcher ? 2 : 0) | (silencer ? 4 : 0));
            }
            if (ServerItem* carried = dynamic_cast<ServerItem*>(item))
                carried->condition = condition;
        }
    }
}

void ALifeSimulator::MoveItem(ServerDynamicObject* item, uint16_t newParent)
{
    if (!item || item->parentId == newParent)
        return;
    if (ServerDynamicObject* old = item->parentId != 0xFFFF ? Object(item->parentId) : nullptr)
    {
        old->children.erase(std::remove(old->children.begin(), old->children.end(), item->id), old->children.end());
        item->position = old->position;
        item->levelVertexId = old->levelVertexId;
        item->gameVertexId = old->gameVertexId;
    }
    item->parentId = 0xFFFF;
    if (ServerDynamicObject* owner = newParent != 0xFFFF ? Object(newParent) : nullptr)
    {
        item->parentId = newParent;
        owner->children.push_back(item->id);
        item->position = owner->position;
        item->levelVertexId = owner->levelVertexId;
        item->gameVertexId = owner->gameVertexId;
    }
    switchablesDirty = true;
}

void ALifeSimulator::SpawnSupplies(ServerDynamicObject* object)
{
    if (!object || object->id == 0)
        return;
    const uint16_t owner = object->id;
    if (const ServerTraderAbstract* trader = dynamic_cast<const ServerTraderAbstract*>(object))
    {
        // CSE_ALifeTraderAbstract::spawn_supplies: their PDA, then their character's supplies.
        const std::string character = trader->specificCharacter;
        Ini* system = engine.SystemIni();
        if (system && system->SectionExist("device_pda"))
            if (ServerItemPda* pda =
                    dynamic_cast<ServerItemPda*>(SpawnItem("device_pda", object->position, object->levelVertexId, object->gameVertexId, owner, true)))
            {
                pda->originalOwner = owner;
                pda->specificCharacter = character;
            }
        const bool ownSupplies = object->customData.find("dont_spawn_character_supplies") == std::string::npos;
        if (!character.empty() && ownSupplies)
            if (const game::SpecificCharacter* description = Characters().Find(character))
                SpawnSuppliesFrom(object, description->supplies);
    }
    if (ServerDynamicObject* still = Object(owner))
        SpawnSuppliesFrom(still, still->customData);
}

ServerDynamicObject* ALifeSimulator::SpawnItem(const std::string& section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
    uint16_t parent, bool registration)
{
    luabind::object instance = CreateEntity(section);
    ServerDynamicObject* object =
        instance.is_valid() ? luabind::object_cast_nothrow<ServerDynamicObject*>(instance, static_cast<ServerDynamicObject*>(nullptr)) : nullptr;
    if (!object)
        return nullptr;
    object->sectionName = section;
    object->rp = 0xFF;
    object->id = NewId();
    object->parentId = parent;
    object->phantomId = 0xFFFF;
    object->position = position;
    object->version = kSpawnVersion;
    object->nameReplace = NameWithId(section, object->id);
    // Weapons come with a full magazine.
    if (ServerItemWeapon* weapon = dynamic_cast<ServerItemWeapon*>(object))
        weapon->ammoElapsed = weapon->magazineSize;
    object->levelVertexId = levelVertex;
    object->gameVertexId = gameVertex;
    object->spawnId = 0xFFFF;
    if (parent != 0xFFFF)
        if (ServerDynamicObject* owner = Object(parent))
        {
            object->position = owner->position;
            object->levelVertexId = owner->levelVertexId;
            object->gameVertexId = owner->gameVertexId;
        }
    Adopt(instance, object);
    try
    {
        if (registration)
            RegisterObject(object);
        SpawnSupplies(object);
        object->on_spawn();
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "alife: creating " + object->nameReplace + ": " + e.what());
    }
    return object;
}

void ALifeSimulator::Release(ServerDynamicObject* object)
{
    if (!object)
        return;
    const uint16_t id = object->id;
    // Its children (what it carries) go with it.
    const std::vector<uint16_t> children = object->children;
    for (uint16_t child : children)
        Release(Object(child));
    try
    {
        object->on_unregister();
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "alife: releasing " + object->nameReplace + ": " + e.what());
    }
    if (object->online)
        Notify(object, false);
    engine.LevelObjectGone(id); // an item's level object, if the scripts had asked for one
    if (object->storyId != 0xFFFFFFFFu)
        stories.erase(object->storyId);
    if (object->parentId != 0xFFFF)
        if (ServerDynamicObject* parent = Object(object->parentId))
            parent->children.erase(std::remove(parent->children.begin(), parent->children.end(), id), parent->children.end());
    objects.erase(id);
    FreeId(id);
    switchablesDirty = true;
}

void ALifeSimulator::OnGroupMember(ServerOnlineOfflineGroup* group, uint16_t member, bool added)
{
    if (ServerMonsterAbstract* monster = dynamic_cast<ServerMonsterAbstract*>(Object(member)))
        monster->groupId = added ? group->id : 0xFFFF;
    switchablesDirty = true;
}

bool ALifeSimulator::Schedulable(const ServerDynamicObject* object) const
{
    // CALifeScheduleRegistry::add, need_update: the smart terrains always; the squads while they're
    // offline (an online squad is updated by its commander's binder); the creatures while they're
    // alive and offline (online ones run on the level).
    if (dynamic_cast<const ServerSmartZone*>(object))
        return true;
    if (dynamic_cast<const ServerOnlineOfflineGroup*>(object))
        return !object->online;
    if (const ServerMonsterAbstract* monster = dynamic_cast<const ServerMonsterAbstract*>(object))
        return monster->directControl && !monster->online && monster->groupId == 0xFFFF && monster->health > 0.001f;
    return false;
}

const std::vector<uint16_t>& ALifeSimulator::Switchables()
{
    if (switchablesDirty)
    {
        switchablesDirty = false;
        switchables.clear();
        for (const auto& [id, entry] : objects)
        {
            const ServerDynamicObject* object = entry.pointer;
            if (id == 0 || object->parentId != 0xFFFF)
                continue;
            if (dynamic_cast<const ServerOnlineOfflineGroup*>(object))
                switchables.push_back(id);
            else if (dynamic_cast<const ServerCreatureAbstract*>(object))
            {
                const ServerMonsterAbstract* monster = dynamic_cast<const ServerMonsterAbstract*>(object);
                if (!monster || monster->groupId == 0xFFFF)
                    switchables.push_back(id);
            }
            else if (IsScriptZone(object))
                switchables.push_back(id);
        }
    }
    return switchables;
}

bool ALifeSimulator::IsScriptZone(const ServerDynamicObject* object)
{
    // Not the classes built on the space restrictor (smart terrains, anomalies, level changers).
    if (!dynamic_cast<const ServerSpaceRestrictor*>(object) || dynamic_cast<const ServerSmartZone*>(object) ||
        dynamic_cast<const ServerLevelChanger*>(object) || dynamic_cast<const ServerCustomZone*>(object))
        return false;
    const auto known = scriptZoneSections.find(object->sectionName);
    if (known != scriptZoneSections.end())
        return known->second;
    Ini* ini = engine.SystemIni();
    const std::string* binding = ini ? ini->ReadString(object->sectionName, "script_binding") : nullptr;
    const bool zone = binding && *binding == "bind_restrictor.bind";
    scriptZoneSections[object->sectionName] = zone;
    return zone;
}

void ALifeSimulator::Notify(ServerDynamicObject* object, bool online)
{
    if (const ServerMonsterAbstract* monster = dynamic_cast<const ServerMonsterAbstract*>(object))
    {
        if (online && monster->health > 0.0f)
            onlineCreatures[object->id];
        else
            onlineCreatures.erase(object->id);
    }
    if (onSwitch)
        onSwitch(object, online);
}

const SmartTerrainTask* ALifeSimulator::TaskOf(ServerMonsterAbstract* monster)
{
    // The scripts keep a creature's smart terrain in their own field (se_stalker, se_monster:
    // m_smart_terrain_id); the engine's own is for the creatures that choose by themselves.
    uint16_t smartId = monster->smartTerrainId;
    try
    {
        if (smartId == 0xFFFF)
        {
            luabind::object instance = ScriptObject(monster->id);
            if (instance.is_valid() && luabind::type(instance) != LUA_TNIL)
            {
                luabind::object field = instance["m_smart_terrain_id"];
                if (luabind::type(field) == LUA_TNUMBER)
                    smartId = static_cast<uint16_t>(luabind::object_cast<int>(field));
            }
        }
        if (smartId != 0xFFFF)
            if (ServerDynamicObject* smart = Object(smartId))
                if (const SmartTerrainTask* task = smart->task(monster))
                    return task;
        if (monster->groupId != 0xFFFF)
            if (ServerDynamicObject* squad = Object(monster->groupId))
                return squad->get_current_task();
    }
    catch (const std::exception&)
    {
        // A creature its smart terrain doesn't know (yet): it stays.
    }
    return nullptr;
}

void ALifeSimulator::UpdateOnline(uint32_t deltaMs)
{
    const ai::LevelGraph* graph = engine.LevelName().empty() ? nullptr : engine.Graphs().Level(engine.LevelName());
    if (!graph || onlineCreatures.empty())
        return;
    const int level = LevelId(engine.LevelName().c_str());
    const ai::CrossTable* cross = engine.Graphs().Cross(engine.LevelName());
    onlineClock += deltaMs;
    int pathsLeft = 2; // A* searches a frame
    const Ini* system = engine.SystemIni();
    for (auto& [id, c] : onlineCreatures)
    {
        ServerMonsterAbstract* monster = dynamic_cast<ServerMonsterAbstract*>(Object(id));
        if (!monster || monster->health <= 0.0f)
            continue;
        if (!c.placed)
        {
            c.placed = true;
            c.nextThink = onlineClock + (id % 16) * 60u; // not all at once
            // A squad comes in at one spot: the others around the first, a metre and a bit apart.
            Fvector at = monster->position;
            if (const ServerOnlineOfflineGroup* group = monster->groupId != 0xFFFF ? dynamic_cast<const ServerOnlineOfflineGroup*>(Object(monster->groupId)) : nullptr)
            {
                const auto it = std::find(group->members.begin(), group->members.end(), id);
                const int index = it == group->members.end() ? 0 : static_cast<int>(it - group->members.begin());
                if (index > 0)
                {
                    const float angle = static_cast<float>(index) * 2.39996f + static_cast<float>(group->id % 100) * 0.0628f;
                    const float radius = 1.2f + 0.4f * static_cast<float>(index / 6);
                    Fvector spread = at;
                    spread.x += std::cos(angle) * radius;
                    spread.z += std::sin(angle) * radius;
                    const float probe[3] = {spread.x, spread.y + 1.0f, spread.z};
                    if (graph->ValidVertexId(graph->VertexId(probe)))
                        at = spread;
                }
            }
            c.walker.Place(*graph, &at.x, monster->torso.x);
            // Their walking and running speeds: a stalker's movement_speeds (free, standing), a monster's Velocity_*FwdNormal.
            if (system)
            {
                auto Number = [&](const std::string& section, const char* line, float& out) {
                    if (const std::string* v = system->ReadString(section, line))
                        if (const float f = static_cast<float>(std::atof(v->c_str())); f > 0.0f)
                            out = f;
                };
                if (const std::string* speeds = system->ReadString(monster->sectionName, "movement_speeds"))
                {
                    const std::string section = GetItem(*speeds, 0);
                    Number(section, "free_stand_walk_forward", c.walkSpeed);
                    Number(section, "free_stand_run_forward", c.runSpeed);
                }
                else
                {
                    Number(monster->sectionName, "Velocity_WalkFwdNormal", c.walkSpeed);
                    Number(monster->sectionName, "Velocity_RunFwdNormal", c.runSpeed);
                }
            }
        }
        // Now and then: where its logic sends it.
        if (onlineClock >= c.nextThink && pathsLeft > 0)
        {
            c.nextThink = onlineClock + 3000;
            const SmartTerrainTask* task = TaskOf(monster);
            if (task && LevelOfVertex(task->gameVertexId) == level)
            {
                const Fvector p = task->position();
                const float* here = c.walker.Position();
                const float dx = p.x - here[0], dz = p.z - here[2];
                const float distance = std::sqrt(dx * dx + dz * dz);
                const uint32_t target = graph->ValidVertexId(task->levelVertexId) ? task->levelVertexId : graph->VertexNear(&p.x);
                if (distance > 1.0f && (target != c.targetVertex || !c.walker.Moving()))
                {
                    --pathsLeft;
                    c.targetVertex = target;
                    c.running = distance > 40.0f;
                    if (!c.walker.GoTo(*graph, target, &p.x))
                        c.nextThink = onlineClock + 10000; // no way there: try again later
                }
            }
        }
        const uint32_t lastVertex = c.walker.Vertex();
        c.walker.Update(*graph, static_cast<float>(deltaMs) / 1000.0f, c.running ? c.runSpeed : c.walkSpeed);
        // Back to the server object: where it is on the level and on the game graph.
        const float* p = c.walker.Position();
        monster->position.set(p[0], p[1], p[2]);
        monster->torso.x = c.walker.Heading();
        if (c.walker.Vertex() != lastVertex && graph->ValidVertexId(c.walker.Vertex()))
        {
            monster->levelVertexId = c.walker.Vertex();
            if (cross)
                if (const uint16_t gv = cross->Vertex(c.walker.Vertex()).gameVertex; gv != ai::kInvalidGameVertex)
                    monster->gameVertexId = gv;
        }
    }
}

void ALifeSimulator::SwitchOnline(ServerDynamicObject* object)
{
    // CSE_ALifeDynamicObject::switch_online (add_online); a squad's switch_online brings its members.
    object->online = true;
    object->switch_online();
    Notify(object, true);
    if (ServerOnlineOfflineGroup* group = dynamic_cast<ServerOnlineOfflineGroup*>(object))
    {
        const std::vector<uint16_t> members = group->members;
        for (uint16_t id : members)
            if (ServerDynamicObject* member = Object(id); member && !member->online)
            {
                member->online = true;
                Notify(member, true);
            }
    }
}

void ALifeSimulator::SwitchOffline(ServerDynamicObject* object)
{
    // CSE_ALifeOnlineOfflineGroup::switch_offline: the squad where its first member is, its members off the level.
    if (ServerOnlineOfflineGroup* group = dynamic_cast<ServerOnlineOfflineGroup*>(object))
    {
        if (!group->members.empty())
            if (const ServerDynamicObject* first = Object(group->members.front()))
            {
                group->position = first->position;
                group->levelVertexId = first->levelVertexId;
                group->gameVertexId = first->gameVertexId;
            }
        const std::vector<uint16_t> members = group->members;
        for (uint16_t id : members)
            if (ServerDynamicObject* member = Object(id); member && member->online)
            {
                member->online = false;
                Notify(member, false);
            }
    }
    object->online = false;
    object->switch_offline();
    Notify(object, false);
}

void ALifeSimulator::TrySwitch(ServerDynamicObject* object, const Fvector& actor, int actorLevel)
{
    // CALifeSwitchManager::try_switch_online / try_switch_offline (CSE_ALifeDynamicObject's and
    // CSE_ALifeOnlineOfflineGroup's): online within the online distance, offline past the offline
    // distance (the switch factor's margin between them), a squad by the nearest of its members.
    const float onlineDistance = switchDistance * (1.0f - switchFactor);
    const float offlineDistance = switchDistance * (1.0f + switchFactor);
    auto Near = [&](const ServerDynamicObject* o, float distance) {
        return actorLevel != 0xFF && LevelOfVertex(o->gameVertexId) == actorLevel && Distance(o->position, actor) <= distance;
    };
    auto AnyNear = [&](float distance) {
        if (const ServerOnlineOfflineGroup* group = dynamic_cast<const ServerOnlineOfflineGroup*>(object))
        {
            for (uint16_t id : group->members)
                if (const ServerDynamicObject* member = Object(id); member && Near(member, distance))
                    return true;
            return false;
        }
        return Near(object, distance);
    };
    if (const ServerOnlineOfflineGroup* group = dynamic_cast<const ServerOnlineOfflineGroup*>(object); group && group->members.empty())
        return;
    if (!object->online)
    {
        // Only what's on the actor's level is in the level registry, so X-Ray asks nothing else: the
        // level first, then the object's script (a Lua call, for every person and monster otherwise).
        if (!AnyNear(1e30f) || !object->can_switch_online())
            return;
        if (object->can_switch_offline() && !AnyNear(onlineDistance))
            return;
        SwitchOnline(object);
    }
    else
    {
        if (!object->can_switch_offline())
            return;
        if (object->can_switch_online() && AnyNear(offlineDistance))
            return;
        SwitchOffline(object);
    }
}

void ALifeSimulator::Update(uint32_t deltaMs)
{
    ServerDynamicObject* actor = Actor();
    if (!actor || objects.empty())
        return;
    if (!engine.LevelName().empty() &&
        (actor->gameVertexId == 0xFFFF || LevelOfVertex(actor->gameVertexId) != LevelId(engine.LevelName().c_str())))
    {
        actor->gameVertexId = 0xFFFF;
        PlaceOnGraphs(actor);
    }
    const int actorLevel = LevelOfVertex(actor->gameVertexId);

    // update_switch: the people and monsters and the squads (the rest of the level's objects are
    // the level's own for now).
    const std::vector<uint16_t> ids = Switchables();
    for (uint16_t id : ids)
    {
        ServerDynamicObject* object = Object(id);
        if (!object || object->parentId != 0xFFFF)
            continue;
        try
        {
            TrySwitch(object, actor->position, actorLevel);
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, "alife: switching " + object->nameReplace + ": " + e.what());
        }
    }

    // The online people and monsters walk.
    UpdateOnline(deltaMs);

    // The scheduler: the next few, round and round.
    uint32_t done = 0;
    auto it = objects.lower_bound(scheduleCursor);
    for (size_t visited = 0, total = objects.size(); visited < total && done < objectsPerUpdate && !objects.empty(); ++visited)
    {
        if (it == objects.end())
            it = objects.begin();
        const uint16_t id = it->first;
        ServerDynamicObject* object = it->second.pointer;
        ++it;
        scheduleCursor = it == objects.end() ? 0 : it->first;
        if (!Schedulable(object))
            continue;
        ++done;
        try
        {
            object->update();
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, "alife: " + object->nameReplace + ":update: " + e.what());
        }
        if (!Object(id))
            it = objects.lower_bound(scheduleCursor); // released by its own update
    }
}

void ALifeSimulator::Died(uint16_t id, uint16_t killer)
{
    ServerCreatureAbstract* creature = dynamic_cast<ServerCreatureAbstract*>(Object(id));
    if (!creature || creature->health <= 0.0f)
        return;
    creature->killerId = killer;
    try
    {
        creature->on_death(killer == 0xFFFF ? nullptr : Object(killer));
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "alife: " + creature->nameReplace + ":on_death: " + e.what());
    }
    if (creature->health > 0.0f)
        creature->health = -1.0f; // (a script's on_death that left out its base class's)
    onlineCreatures.erase(id); // a body stays where it fell
    // CSE_ALifeOnlineOfflineGroup::notify_on_member_death, unless the scripts took it out already.
    if (ServerMonsterAbstract* monster = dynamic_cast<ServerMonsterAbstract*>(creature); monster && monster->groupId != 0xFFFF)
        if (ServerOnlineOfflineGroup* group = dynamic_cast<ServerOnlineOfflineGroup*>(Object(monster->groupId)))
            group->unregister_member(id);
    switchablesDirty = true;
}

uint64_t ALifeSimulator::GameTime() const { return engine.GetHost().GameTime(); }

void ALifeSimulator::MoveOffline(ServerALifeObject& object, GraphMovement& movement, const SmartTerrainTask* task, float goingSpeed,
    float levelGoingSpeed, const std::vector<TerrainMask>& terrain)
{
    const ai::GameGraph* graph = engine.Graphs().Game();
    if (!graph || !task || !graph->ValidVertexId(task->gameVertexId) || !graph->ValidVertexId(object.gameVertexId))
        return; // ePathTypeNoPath
    // target
    movement.targetGameVertex = task->gameVertexId;
    movement.targetLevelVertex = task->levelVertexId;
    movement.targetPosition = task->position();

    // update: the game time gone by since the last one (none the first time).
    const uint64_t now = GameTime();
    if (now <= movement.lastUpdate)
        return;
    const uint64_t delta = now - movement.lastUpdate;
    const bool first = movement.lastUpdate == 0;
    movement.lastUpdate = now;
    if (first)
        return;
    // completed
    if (movement.targetGameVertex == object.gameVertexId && movement.targetLevelVertex == object.levelVertexId)
        return;
    // actual, else actualize: the path through the vertices its masks allow.
    if (movement.path.empty() || movement.path.front() != movement.targetGameVertex)
    {
        movement.path.clear();
        auto accessible = [&](uint32_t vertex) {
            const uint8_t* types = graph->Vertices()[vertex].vertexTypes;
            for (const TerrainMask& mask : terrain)
                if ((mask[0] == 255 || mask[0] == types[0]) && (mask[1] == 255 || mask[1] == types[1]) &&
                    (mask[2] == 255 || mask[2] == types[2]) && (mask[3] == 255 || mask[3] == types[3]))
                    return true;
            return false;
        };
        const std::vector<uint32_t> found = graph->FindPath(object.gameVertexId, movement.targetGameVertex, accessible);
        if (found.empty())
            return;
        movement.path.assign(found.rbegin(), found.rend());
        if (movement.path.size() > 1)
            movement.walked = 0.0f;
    }

    // follow_path
    if (movement.path.back() != object.gameVertexId)
    {
        movement.path.clear(); // make_inactual: it was moved
        return;
    }
    if (movement.path.size() == 1)
    {
        movement.walked = 0.0f;
        object.levelVertexId = movement.targetLevelVertex;
        object.position = movement.targetPosition;
        return;
    }
    const int currentLevel = LevelId(engine.LevelName().c_str());
    float seconds = static_cast<float>(delta) / 1000.0f;
    while (movement.path.size() > 1)
    {
        const float speed = std::max(0.01f, LevelOfVertex(object.gameVertexId) == currentLevel ? levelGoingSpeed : goingSpeed);
        float distance = seconds / timeFactor * speed;
        const uint16_t next = movement.path[movement.path.size() - 2];
        const float between = graph->EdgeDistance(object.gameVertexId, next);
        if (between < 0.0f)
        {
            movement.path.clear();
            return;
        }
        if (between > distance + movement.walked)
        {
            movement.walked += distance;
            return;
        }
        distance += movement.walked - between;
        seconds = distance * timeFactor / speed;
        movement.walked = 0.0f;
        movement.path.pop_back();
        // CALifeGraphRegistry::change: at the next vertex, on its level point.
        const ai::GameGraph::Vertex& v = graph->Vertices()[next];
        object.gameVertexId = next;
        object.position.set(v.levelPoint[0], v.levelPoint[1], v.levelPoint[2]);
        object.levelVertexId = v.levelVertexId;
    }
}

bool ALifeSimulator::HasInfo(uint16_t id, const char* info) const
{
    auto it = infos.find(id);
    return it != infos.end() && info && std::find(it->second.begin(), it->second.end(), info) != it->second.end();
}

void ALifeSimulator::GiveInfo(uint16_t id, const char* info)
{
    if (!info || HasInfo(id, info))
        return;
    infos[id].push_back(info);
}

void ALifeSimulator::DisableInfo(uint16_t id, const char* info)
{
    auto it = infos.find(id);
    if (it != infos.end() && info)
        it->second.erase(std::remove(it->second.begin(), it->second.end(), info), it->second.end());
}

const game::CharacterLibrary& ALifeSimulator::Characters()
{
    if (!charactersLoaded)
    {
        charactersLoaded = true;
        if (Ini* ini = engine.SystemIni())
        {
            Engine* e = &engine;
            characters.Load(*ini, [e](const std::string& file, std::string& text) {
                std::string path = file;
                std::replace(path.begin(), path.end(), '\\', '/');
                return e->GetHost().ReadFile(e->ConfigDir() + "/" + path, text);
            });
        }
    }
    return characters;
}

const game::Communities& ALifeSimulator::CommunityTable()
{
    if (!communitiesLoaded)
    {
        communitiesLoaded = true;
        if (Ini* ini = engine.SystemIni())
        {
            communities.Load(*ini);
            auto Limits = [&](const char* line, int out[2]) {
                if (const std::string* v = ini->ReadString("action_points", line))
                {
                    out[0] = std::atoi(GetItem(*v, 0).c_str());
                    out[1] = std::atoi(GetItem(*v, 1).c_str());
                }
            };
            Limits("personal_goodwill_limits", personalLimits);
            Limits("community_goodwill_limits", communityLimits);
        }
    }
    return communities;
}

void ALifeSimulator::ResolveSpecificCharacter(ServerTraderAbstract* trader, ServerAbstract* object)
{
    if (!trader->specificCharacter.empty())
        return;
    const game::CharacterLibrary& library = Characters();
    const std::string id = library.Pick(trader->characterProfile,
        [this](const std::string& c) { return takenCharacters.count(c) != 0; },
        [this](int n) {
            randomState = randomState * 1664525u + 1013904223u;
            return n > 0 ? static_cast<int>((randomState >> 8) % static_cast<uint32_t>(n)) : 0;
        });
    const game::SpecificCharacter* c = id.empty() ? nullptr : library.Find(id);
    if (!c)
        return;
    // CSE_ALifeTraderAbstract::set_specific_character
    trader->specificCharacter = id;
    ++takenCharacters[id];
    if (ServerDynamicObjectVisual* visual = dynamic_cast<ServerDynamicObjectVisual*>(object); visual && !c->visual.empty())
        visual->visualName = c->visual;
    if (trader->communityIndex == -1)
    {
        trader->communityIndex = CommunityTable().Index(c->community);
        if (ServerCreatureAbstract* creature = dynamic_cast<ServerCreatureAbstract*>(object))
            creature->team = static_cast<uint8_t>(std::max(trader->communityIndex, 0));
    }
    if (trader->traderRank == game::kNoRank)
        trader->traderRank = c->rank;
    if (trader->traderReputation == game::kNoReputation)
        trader->traderReputation = c->reputation;
    trader->characterIcon = c->icon;
    trader->characterName = c->name;
    // GENERATE_NAME_<set>: a first and a last name of the set's, picked at random from the string
    // table's name_<set>_<n> and lname_<set>_<n> (system.ltx's [stalker_names_<set>] says how many).
    static const std::string kGenerate = "GENERATE_NAME_";
    if (const size_t at = c->name.find(kGenerate); at != std::string::npos)
    {
        const std::string subset = c->name.substr(at + kGenerate.size());
        const Ini* system = engine.SystemIni();
        const std::string section = "stalker_names_" + subset;
        const std::string* names = system ? system->ReadString(section, "name_cnt") : nullptr;
        const std::string* lastNames = system ? system->ReadString(section, "last_name_cnt") : nullptr;
        if (names && lastNames)
        {
            auto random = [this](int n) {
                randomState = randomState * 1664525u + 1013904223u;
                return n > 0 ? static_cast<int>((randomState >> 8) % static_cast<uint32_t>(n)) : 0;
            };
            const std::string first = "name_" + subset + "_" + std::to_string(random(std::atoi(names->c_str())));
            const std::string last = "lname_" + subset + "_" + std::to_string(random(std::atoi(lastNames->c_str())));
            ui::StringTable& strings = engine.UiContext().strings;
            trader->characterName = strings.Translate(first) + " " + strings.Translate(last);
        }
    }
}

int ALifeSimulator::Goodwill(uint16_t from, uint16_t to) const
{
    auto it = personalGoodwill.find({from, to});
    return it == personalGoodwill.end() ? 0 : it->second;
}

void ALifeSimulator::SetGoodwill(uint16_t from, uint16_t to, int goodwill)
{
    CommunityTable();
    personalGoodwill[{from, to}] = std::clamp(goodwill, personalLimits[0], personalLimits[1]);
}

void ALifeSimulator::ClearRelations(uint16_t from)
{
    for (auto it = personalGoodwill.begin(); it != personalGoodwill.end();)
        it = it->first.first == from ? personalGoodwill.erase(it) : std::next(it);
}

int ALifeSimulator::CommunityGoodwill(int community, uint16_t to) const
{
    auto it = communityGoodwill.find({community, to});
    return it == communityGoodwill.end() ? 0 : it->second;
}

void ALifeSimulator::SetCommunityGoodwill(int community, uint16_t to, int goodwill)
{
    CommunityTable();
    communityGoodwill[{community, to}] = std::clamp(goodwill, communityLimits[0], communityLimits[1]);
}

int ALifeSimulator::CommunityOf(uint16_t id) const
{
    const ServerTraderAbstract* trader = dynamic_cast<const ServerTraderAbstract*>(Object(id));
    return trader ? trader->communityIndex : -1;
}

int ALifeSimulator::GeneralGoodwill(uint16_t from, uint16_t to)
{
    // g_get_general_goodwill_between: personal, plus the community's toward the other, plus community to community.
    const int fromCommunity = CommunityOf(from), toCommunity = CommunityOf(to);
    if (fromCommunity == -1 && !dynamic_cast<ServerTraderAbstract*>(Object(from)))
        return 0;
    return Goodwill(from, to) + CommunityGoodwill(fromCommunity, to) + CommunityTable().Relation(fromCommunity, toCommunity);
}

void ALifeDeleter::operator()(ALifeSimulator* simulator) const { delete simulator; }

bool Engine::StartGame(std::string& error)
{
    // CALifeSimulator: the simulator exists before the scripts' start_game_callback, then a new
    // game's objects come in from all.spawn (or, without one, the actor on its own).
    alife.reset();
    allSpawn.reset();
    mapSpots.clear();
    actorStatistics.clear();
    ranking.clear();
    alife.reset(new ALifeSimulator(*this));
    std::unique_ptr<Ini> alifeLtx = OpenConfig("alife.ltx");
    const std::string* callback = alifeLtx->ReadString("alife", "start_game_callback");
    const bool ok = CallFunction(callback ? *callback : std::string("_G.start_game_callback"), error);

    std::string bytes;
    if (host.ReadFile(dataDir + "/spawns/all.spawn", bytes))
    {
        auto spawn = std::make_shared<game::AllSpawn>();
        if (spawn->Read(Bytes(bytes.begin(), bytes.end())))
        {
            allSpawn = spawn;
            std::string spawnError;
            if (!alife->NewGame(*spawn, spawnError))
                host.Log(LogLevel::Warning, "all.spawn: " + spawnError);
        }
    }
    if (!alife->Actor())
        if (ServerDynamicObject* actor = alife->Create("actor", 0, "actor"))
            alife->Register(actor);

    // The people and monsters coming onto the level and leaving it, for the host to show and for
    // their level objects (UpdateLevelObjects).
    alifeSwitches.clear();
    pendingLevelObjects.clear();
    ALifeSimulator* simulator = alife.get();
    alife->onSwitch = [this, simulator](ServerDynamicObject* object, bool online) {
        const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object);
        if (object->id != 0 && !creature && simulator->IsScriptZone(object))
        {
            pendingLevelObjects.emplace_back(object->id, online); // a level object only: nothing to show
            return;
        }
        if (!creature || object->id == 0)
            return;
        pendingLevelObjects.emplace_back(object->id, online);
        ALifeSwitch s;
        s.id = object->id;
        s.online = online;
        s.name = object->nameReplace;
        s.section = object->sectionName;
        s.visual = creature->visualName;
        s.position[0] = object->position.x;
        s.position[1] = object->position.y;
        s.position[2] = object->position.z;
        s.heading = creature->torso.x;
        s.alive = creature->health > 0.0f;
        s.stalker = dynamic_cast<const ServerTraderAbstract*>(object) != nullptr;
        if (const ServerMonsterAbstract* monster = dynamic_cast<const ServerMonsterAbstract*>(object); monster && monster->groupId != 0xFFFF)
        {
            s.squad = monster->groupId;
            if (const ServerOnlineOfflineGroup* group = dynamic_cast<const ServerOnlineOfflineGroup*>(simulator->Object(monster->groupId)))
            {
                const auto it = std::find(group->members.begin(), group->members.end(), object->id);
                s.squadIndex = it == group->members.end() ? 0 : static_cast<int>(it - group->members.begin());
            }
        }
        alifeSwitches.push_back(std::move(s));
    };
    return ok;
}

void Engine::UpdateALife(uint32_t deltaMs)
{
    if (!alife)
        return;
    alife->Update(deltaMs);
    SyncActorInventory();
    UpdateLevelObjects(deltaMs);
    UpdateTasks();
    UpdateNews();
}

bool Engine::HasALife() const { return alife && alife->HasSpawn(); }

std::vector<CreaturePose> Engine::CreaturePoses() const
{
    std::vector<CreaturePose> poses;
    if (alife)
        alife->ForEachOnlinePose([&](const ALifeSimulator::OnlinePose& p) {
            CreaturePose pose;
            pose.id = p.id;
            pose.position[0] = p.position.x;
            pose.position[1] = p.position.y;
            pose.position[2] = p.position.z;
            pose.heading = p.heading;
            pose.movement = p.movement;
            poses.push_back(pose);
        });
    return poses;
}

std::string Engine::DescribeALife() const
{
    if (!alife)
        return "no game started";
    size_t squads = 0, creatures = 0, online = 0, smarts = 0;
    alife->ForEach([&](const ServerDynamicObject* object) {
        if (dynamic_cast<const ServerOnlineOfflineGroup*>(object))
            ++squads;
        else if (dynamic_cast<const ServerSmartZone*>(object))
            ++smarts;
        else if (object->id != 0 && dynamic_cast<const ServerCreatureAbstract*>(object))
        {
            ++creatures;
            online += object->online ? 1 : 0;
        }
    });
    const ServerDynamicObject* actor = alife->Actor();
    const char* level = actor ? alife->LevelName(alife->LevelOfVertex(actor->gameVertexId)) : "";
    std::string text = std::to_string(alife->ObjectCount()) + " objects: " + std::to_string(squads) + " squads, " +
        std::to_string(creatures) + " people and monsters (" + std::to_string(online) + " online), " + std::to_string(smarts) +
        " smart terrains; the actor on " + (level && *level ? level : "no level");
    if (!actor)
        return text;
    // Where the actor is, and the nearest person or monster on its level: what switching online goes by.
    char buffer[160];
    std::snprintf(buffer, sizeof(buffer), " at (%.1f, %.1f, %.1f), game vertex %u", actor->position.x, actor->position.y,
        actor->position.z, static_cast<unsigned>(actor->gameVertexId));
    text += buffer;
    const int actorLevel = alife->LevelOfVertex(actor->gameVertexId);
    const ServerDynamicObject* nearest = nullptr;
    float nearestDistance = 0.0f;
    size_t onLevel = 0;
    alife->ForEach([&](const ServerDynamicObject* object) {
        if (object->id == 0 || !dynamic_cast<const ServerCreatureAbstract*>(object) || alife->LevelOfVertex(object->gameVertexId) != actorLevel)
            return;
        ++onLevel;
        const float distance = Distance(object->position, actor->position);
        if (!nearest || distance < nearestDistance)
        {
            nearest = object;
            nearestDistance = distance;
        }
    });
    text += "; " + std::to_string(onLevel) + " people and monsters on its level";
    if (nearest)
    {
        std::snprintf(buffer, sizeof(buffer), ", the nearest %.0f m away (switch distance %.0f m): ", nearestDistance, alife->SwitchDistance());
        text += buffer + nearest->nameReplace + (nearest->online ? " (online)" : "") +
            (nearest->can_switch_online() ? "" : " (can't switch online)") + (nearest->parentId != 0xFFFF ? " (held)" : "");
    }
    return text;
}

void Engine::ALifeDied(uint16_t id, uint16_t killer)
{
    // X-Ray always has a hit's initiator, the victim itself when nobody else hit it (bleeding,
    // radiation, a fall); the scripts' death callbacks and on_death count on one. Hits Noolith
    // doesn't know the hitter of yet (the anomalies') count as the victim's own.
    if (killer == 0xFFFF)
        killer = id;
    LevelObjectDied(id, killer);
    if (alife)
        alife->Died(id, killer);
}

namespace
{
ALifeSimulator* GetALife(lua_State* L)
{
    Engine* engine = Engine::Get(L);
    return engine ? engine->ALife() : nullptr;
}

ServerDynamicObject* AlifeObject(const ALifeSimulator* self, uint16_t id) { return self->Object(id); }
ServerDynamicObject* AlifeObjectNoAssert(const ALifeSimulator* self, uint16_t id, bool) { return self->Object(id); }
ServerDynamicObject* AlifeObjectByName(const ALifeSimulator* self, const char* name) { return self->ObjectByName(name); }
ServerDynamicObject* AlifeStoryObject(const ALifeSimulator* self, uint32_t storyId) { return self->StoryObject(storyId); }
uint16_t AlifeSpawnId(const ALifeSimulator* self, uint32_t spawnStoryId) { return self->SpawnIdOf(spawnStoryId); }
bool ValidObjectId(const ALifeSimulator*, uint16_t id) { return id != 0xFFFF; }
bool HasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return self->HasInfo(id, info); }
bool DontHasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return !self->HasInfo(id, info); }

ServerDynamicObject* AlifeCreate(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex)
{
    return section ? self->SpawnItem(section, position, levelVertex, gameVertex, 0xFFFF) : nullptr;
}

ServerDynamicObject* AlifeCreateChild(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
    uint16_t parent)
{
    if (!section)
        return nullptr;
    if (parent != 0xFFFF && !self->Object(parent))
        return nullptr; // "! invalid parent id specified"
    return self->SpawnItem(section, position, levelVertex, gameVertex, parent);
}

ServerDynamicObject* AlifeCreateChildRegistered(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex,
    uint16_t gameVertex, uint16_t parent, bool registration)
{
    if (!section || (parent != 0xFFFF && !self->Object(parent)))
        return nullptr;
    return self->SpawnItem(section, position, levelVertex, gameVertex, parent, registration);
}

ServerDynamicObject* AlifeCreateAmmo(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
    uint16_t parent, int count)
{
    ServerDynamicObject* object = AlifeCreateChild(self, section, position, levelVertex, gameVertex, parent);
    if (ServerItemAmmo* ammo = dynamic_cast<ServerItemAmmo*>(object))
        ammo->ammoLeft = static_cast<uint16_t>(std::max(0, count));
    return object;
}

void AlifeRelease(ALifeSimulator* self, ServerAbstract* object, bool)
{
    if (ServerDynamicObject* dynamic = dynamic_cast<ServerDynamicObject*>(object))
        self->Release(self->Object(dynamic->id) == dynamic ? dynamic : nullptr);
}

void AlifeReleaseOne(ALifeSimulator* self, ServerAbstract* object) { AlifeRelease(self, object, true); }

void AlifeSetSwitchOnline(ALifeSimulator* self, uint16_t id, bool value)
{
    if (ServerDynamicObject* o = self->Object(id))
        o->set_switch_online(value);
}

void AlifeSetSwitchOffline(ALifeSimulator* self, uint16_t id, bool value)
{
    if (ServerDynamicObject* o = self->Object(id))
        o->set_switch_offline(value);
}

void AlifeSetInteractive(ALifeSimulator* self, uint16_t id, bool value)
{
    if (ServerDynamicObject* o = self->Object(id))
        o->set_interactive(value);
}

void AlifeTeleport(ALifeSimulator* self, uint16_t id, uint16_t gameVertex, uint32_t levelVertex, const Fvector& position)
{
    if (ServerDynamicObject* o = self->Object(id))
    {
        o->gameVertexId = gameVertex;
        o->levelVertexId = levelVertex;
        o->position = position;
    }
}

void AlifeKillEntity(ALifeSimulator*, ServerAbstract* victim, uint16_t, ServerAbstract* killer)
{
    if (ServerMonsterAbstract* monster = dynamic_cast<ServerMonsterAbstract*>(victim))
    {
        monster->kill();
        if (killer)
            monster->killerId = killer->id;
        monster->on_death(killer);
    }
}

void AlifeKillEntity2(ALifeSimulator* self, ServerAbstract* victim, uint16_t gameVertex) { AlifeKillEntity(self, victim, gameVertex, nullptr); }
void AlifeKillEntity1(ALifeSimulator* self, ServerAbstract* victim) { AlifeKillEntity(self, victim, 0xFFFF, nullptr); }
void AlifeRestriction(ALifeSimulator*, ServerAbstract*, uint16_t) {}
void AlifeRemoveAllRestrictions(ALifeSimulator*, uint16_t, int) {}
void AlifeIgnoreInt(ALifeSimulator*, int) {}

int RelationCommunityGoodwill(lua_State* L, const char* community, int id)
{
    ALifeSimulator* a = GetALife(L);
    return a && community ? a->CommunityGoodwill(a->CommunityTable().Index(community), static_cast<uint16_t>(id)) : 0;
}

void RelationSetCommunityGoodwill(lua_State* L, const char* community, int id, int value)
{
    if (ALifeSimulator* a = GetALife(L); a && community)
        a->SetCommunityGoodwill(a->CommunityTable().Index(community), static_cast<uint16_t>(id), value);
}

void RelationChangeCommunityGoodwill(lua_State* L, const char* community, int id, int delta)
{
    if (ALifeSimulator* a = GetALife(L); a && community)
    {
        const int index = a->CommunityTable().Index(community);
        a->SetCommunityGoodwill(index, static_cast<uint16_t>(id), a->CommunityGoodwill(index, static_cast<uint16_t>(id)) + delta);
    }
}

int RelationCommunity(lua_State* L, const char* from, const char* to)
{
    ALifeSimulator* a = GetALife(L);
    return a && from && to ? a->CommunityTable().Relation(a->CommunityTable().Index(from), a->CommunityTable().Index(to)) : 0;
}

void RelationSetCommunity(lua_State* L, const char* from, const char* to, int value)
{
    if (ALifeSimulator* a = GetALife(L); a && from && to)
        a->MutableCommunityTable().SetRelation(a->CommunityTable().Index(from), a->CommunityTable().Index(to), value);
}

int RelationGeneralGoodwill(lua_State* L, uint16_t from, uint16_t to)
{
    ALifeSimulator* a = GetALife(L);
    return a ? a->GeneralGoodwill(from, to) : 0;
}

void AlifeIterateObjects(ALifeSimulator* self, luabind::object callback)
{
    std::vector<uint16_t> ids;
    self->ForEach([&](ServerDynamicObject* o) { ids.push_back(o->id); });
    for (uint16_t id : ids)
    {
        luabind::object script = self->ScriptObject(id);
        if (script.is_valid() && luabind::call_function<bool>(callback, script))
            break;
    }
}
} // namespace

void ExportALife(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();
    module(L)
    [
        class_<ALifeSimulator>("alife_simulator")
            .def("actor", &ALifeSimulator::Actor)
            .def("object", &AlifeObject)
            .def("object", &AlifeObjectNoAssert)
            .def("object", &AlifeObjectByName)
            .def("story_object", &AlifeStoryObject)
            .def("spawn_id", &AlifeSpawnId)
            .def("valid_object_id", &ValidObjectId)
            .def("has_info", &HasInfo)
            .def("dont_has_info", &DontHasInfo)
            .def("create", &AlifeCreate)
            .def("create", &AlifeCreateChild)
            .def("create", &AlifeCreateChildRegistered)
            .def("create_ammo", &AlifeCreateAmmo)
            .def("release", &AlifeRelease)
            .def("release", &AlifeReleaseOne)
            .def("set_switch_online", &AlifeSetSwitchOnline)
            .def("set_switch_offline", &AlifeSetSwitchOffline)
            .def("set_interactive", &AlifeSetInteractive)
            .def("teleport_object", &AlifeTeleport)
            .def("kill_entity", &AlifeKillEntity)
            .def("kill_entity", &AlifeKillEntity2)
            .def("kill_entity", &AlifeKillEntity1)
            .def("add_in_restriction", &AlifeRestriction)
            .def("add_out_restriction", &AlifeRestriction)
            .def("remove_in_restriction", &AlifeRestriction)
            .def("remove_out_restriction", &AlifeRestriction)
            .def("remove_all_restrictions", &AlifeRemoveAllRestrictions)
            .def("set_objects_per_update", &ALifeSimulator::ObjectsPerUpdate)
            .def("set_process_time", &AlifeIgnoreInt)
            .def("iterate_objects", &AlifeIterateObjects)
            .def("switch_distance", (float (ALifeSimulator::*)() const)(&ALifeSimulator::SwitchDistance))
            .def("switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("set_switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("level_name", &ALifeSimulator::LevelName)
            .def("level_id", &ALifeSimulator::LevelId),

        def("alife", &GetALife),

        namespace_("relation_registry")
        [
            def("community_goodwill", &RelationCommunityGoodwill),
            def("set_community_goodwill", &RelationSetCommunityGoodwill),
            def("change_community_goodwill", &RelationChangeCommunityGoodwill),
            def("community_relation", &RelationCommunity),
            def("set_community_relation", &RelationSetCommunity),
            def("get_general_goodwill_between", &RelationGeneralGoodwill)
        ]
    ];
}
} // namespace noolith::script
