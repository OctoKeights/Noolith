// The A-Life simulator as the scripts see it, the parts ported so far: alife() (CALifeSimulator,
// OpenXRay xrGame/alife_simulator_script.cpp) with its object registry, the known info portions
// and the objects the scripts create; and a new game's objects from all.spawn
// (CALifeSimulatorBase::spawn_new_objects, CALifeSpawnRegistry): every spawn point's entity made
// by its class (the scripts' server classes through the object factory, the engine's own in
// ServerEntities.cpp), read from its spawn packet and registered, as X-Ray does when a game starts.

#include "Compiler.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/AllSpawn.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "ScriptCore.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <sstream>

namespace noolith::script
{
ALifeSimulator::ALifeSimulator(Engine& inEngine) : engine(inEngine)
{
    std::unique_ptr<Ini> alife = engine.OpenConfig("alife.ltx");
    if (const std::string* distance = alife->ReadString("alife", "switch_distance"))
        switchDistance = static_cast<float>(std::atof(distance->c_str()));
}

ALifeSimulator::~ALifeSimulator()
{
    // The objects go without their scripts being called (the scripts are going too).
    objects.clear();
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
    if (storyId == 0xFFFFFFFFu)
        return nullptr;
    for (const auto& [id, entry] : objects)
        if (entry.pointer->storyId == storyId)
            return entry.pointer;
    return nullptr;
}

luabind::object ALifeSimulator::ScriptObject(uint16_t id) const
{
    auto it = objects.find(id);
    if (it == objects.end())
        return luabind::object();
    if (it->second.script.is_valid())
        return it->second.script;
    return luabind::object(engine.State(), it->second.pointer);
}

bool ALifeSimulator::Make(const std::string& section, Entry& entry, bool allowGeneric, std::string& error)
{
    // CObjectFactory::server_object: the script server class registered for the section's class,
    // else the engine's class.
    Ini* ini = engine.SystemIni();
    const std::string* classText = ini ? ini->ReadString(section, "class") : nullptr;
    if (!classText)
    {
        error = "no class for section " + section;
        return false;
    }
    const uint64_t clsid = MakeClsid(*classText);
    const ObjectFactory::Item* item = engine.Factory().Find(clsid);
    if (item && item->script && item->server.is_valid())
    {
        try
        {
            luabind::object serverClass = item->server;
            entry.script = serverClass(section.c_str());
        }
        catch (const std::exception& e)
        {
            error = item->serverClass + "(" + section + "): " + e.what();
            return false;
        }
        entry.pointer = luabind::object_cast_nothrow<ServerDynamicObject*>(entry.script, static_cast<ServerDynamicObject*>(nullptr));
        if (!entry.pointer)
        {
            entry.script = luabind::object();
            error = item->serverClass + " isn't a cse_alife_dynamic_object (its engine base class isn't ported)";
            return false;
        }
    }
    else
    {
        entry.owned = MakeEngineServerObject(ClsidText(clsid), section.c_str());
        if (!entry.owned)
        {
            if (!allowGeneric)
            {
                error = "the engine class " + ClsidText(clsid) + " of " + section + " isn't ported";
                return false;
            }
            // The object exists for the scripts to find; only the common header of its state is read.
            ++unknownClasses[ClsidText(clsid)];
            engine.ReportMissing("server class " + ClsidText(clsid));
            entry.owned = std::make_unique<ServerDynamicObject>(section.c_str());
            entry.generic = true;
        }
        entry.pointer = entry.owned.get();
    }
    entry.pointer->scriptClsid = engine.Factory().ScriptClsid(clsid);
    return true;
}

uint16_t ALifeSimulator::NextId() const
{
    // xrServer::PerformIDgen: the lowest free id (0 is the actor's).
    uint16_t id = 1;
    for (const auto& [taken, entry] : objects)
    {
        if (taken > id)
            break;
        if (taken == id)
            ++id;
    }
    return id;
}

ServerDynamicObject* ALifeSimulator::Spawn(const SpawnVertex& vertex, uint16_t id)
{
    // The section first (a plain read of the header), then the object of its class reads the whole packet.
    NetPacket packet(vertex.spawnPacket);
    ServerAbstract probe("");
    std::string error;
    if (!probe.Spawn_Read(packet, &error))
    {
        ++failed;
        engine.Log(LogLevel::Warning, "all.spawn vertex " + std::to_string(vertex.vertexId) + ": " + error);
        return nullptr;
    }
    Entry entry;
    if (!Make(probe.sectionName, entry, true, error))
    {
        ++failed;
        engine.Log(LogLevel::Error, "The server object " + probe.nameReplace + " (" + probe.sectionName + "): " + error);
        return nullptr;
    }
    ServerDynamicObject* object = entry.pointer;
    packet.r_seek(0);
    object->Spawn_Read(packet); // a script's STATE_Read may throw: the caller logs it and goes on
    object->id = id;
    spawnVersion = object->version;
    spawnScriptVersion = object->scriptVersion;
    if (!entry.generic && (object->stateRead != object->stateSize || packet.Overrun()))
    {
        // Too little read, or too much (the packet stops a read at its end, so an over-read shows as
        // its overrun flag, not as a count past the size).
        Mismatch& mismatch = mismatches[object->ClassName()];
        if (mismatch.count++ == 0)
        {
            mismatch.read = object->stateRead;
            mismatch.size = object->stateSize;
            mismatch.overrun = packet.Overrun();
            mismatch.example = object->nameReplace;
        }
    }
    ++fromSpawnFile;
    ++(entry.script.is_valid() ? scriptClassCount : engineClassCount);
    objects[id] = std::move(entry);
    return object;
}

void ALifeSimulator::SpawnNewObjects(const AllSpawn& spawns)
{
    // As in X-Ray, every spawn packet is read before any object registers (CALifeSpawnRegistry::load
    // makes the spawn points' entities, then spawn_new_objects registers them): the scripts' STATE_Read
    // of one object (a smart cover putting itself in its registry) is seen by another's on_register
    // (a smart terrain's jobs naming that cover) whatever their order in the file. The actor is
    // registered last, with id 0 as X-Ray gives it: its on_register fills the simulation's start
    // positions from the smart terrains.
    std::vector<ServerDynamicObject*> made;
    ServerDynamicObject* actor = nullptr;
    made.reserve(spawns.vertices.size());
    uint16_t nextId = 1;
    for (const SpawnVertex& vertex : spawns.vertices)
    {
        NetPacket packet(vertex.spawnPacket);
        ServerAbstract probe("");
        const bool isActor = probe.Spawn_Read(packet) && probe.sectionName == "actor" && !actor;
        try
        {
            ServerDynamicObject* object = Spawn(vertex, isActor ? 0 : nextId);
            if (!object)
                continue;
            if (isActor)
                actor = object;
            else
            {
                ++nextId;
                made.push_back(object);
            }
        }
        catch (const std::exception& e)
        {
            ++failed;
            engine.Log(LogLevel::Error, "all.spawn vertex " + std::to_string(vertex.vertexId) + ": " + e.what());
            if (!isActor)
                ++nextId; // the id stays unused, as X-Ray's would
        }
    }
    // Every object's on_before_register (where smart covers and smart terrains put themselves in
    // their registries) before any on_register (where a smart terrain's jobs name its covers,
    // wherever they are in the file), as CALifeSimulatorBase::load does.
    if (actor)
        made.push_back(actor);
    for (ServerDynamicObject* object : made)
        BeforeRegister(object);
    for (ServerDynamicObject* object : made)
        FinishRegister(object);
    engine.Log(LogLevel::Info, Report());
}

ServerDynamicObject* ALifeSimulator::CreateObject(const std::string& section, const Fvector& position, uint32_t levelVertex,
    uint16_t gameVertex, uint16_t parent, std::string* error)
{
    // CALifeSimulator::spawn_item: the object is named after its section, placed where the
    // scripts say, registered at once.
    Entry entry;
    std::string why;
    if (!Make(section, entry, false, why))
    {
        if (error)
            *error = why;
        return nullptr;
    }
    ServerDynamicObject* object = entry.pointer;
    object->id = NextId();
    object->nameReplace = section;
    object->position = position;
    object->levelVertexId = levelVertex;
    object->gameVertexId = gameVertex;
    object->parentId = parent;
    object->version = spawnVersion;
    object->scriptVersion = spawnScriptVersion;
    ++created;
    objects[object->id] = std::move(entry);
    Register(object);
    return object;
}

void ALifeSimulator::Release(uint16_t id)
{
    // The objects inside it go first.
    std::vector<uint16_t> children;
    for (const auto& [childId, entry] : objects)
        if (entry.pointer->parentId == id && childId != id)
            children.push_back(childId);
    for (uint16_t child : children)
        Release(child);

    auto it = objects.find(id);
    if (it == objects.end())
        return;
    ServerDynamicObject* object = it->second.pointer;
    try
    {
        object->on_unregister();
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The server object " + object->nameReplace + ": " + e.what());
    }
    if (auto* monster = dynamic_cast<ServerMonsterAbstract*>(object); monster && monster->groupId != 0xFFFF)
        if (auto* group = dynamic_cast<ServerOnlineOfflineGroup*>(Object(monster->groupId)))
            group->unregister_member(id);
    if (auto* group = dynamic_cast<ServerOnlineOfflineGroup*>(object))
        for (auto& [memberId, member] : group->members)
            if (member)
                member->groupId = 0xFFFF;
    auto count = classCounts.find(object->ClassName());
    if (count != classCounts.end() && count->second > 0)
        --count->second;
    infos.erase(id);
    objects.erase(it);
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

bool ALifeSimulator::BeforeRegister(ServerDynamicObject* object)
{
    ++classCounts[object->ClassName()];
    PlaceOnGraphs(object);
    try
    {
        object->on_before_register();
        return true;
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The server object " + object->nameReplace + ": " + e.what());
        return false;
    }
}

bool ALifeSimulator::FinishRegister(ServerDynamicObject* object)
{
    // CALifeSimulatorBase::register_object's on_register, then the object's on_spawn as a new game's spawn does it.
    try
    {
        object->on_register();
        object->on_spawn();
        return true;
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The server object " + object->nameReplace + ": " + e.what());
        return false;
    }
}

bool ALifeSimulator::Register(ServerDynamicObject* object)
{
    const bool before = BeforeRegister(object);
    return FinishRegister(object) && before;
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

std::string ALifeSimulator::Report() const
{
    std::ostringstream out;
    out << "A-Life: " << objects.size() << " server objects (" << fromSpawnFile << " from all.spawn: " << scriptClassCount
        << " of script classes, " << engineClassCount << " of engine classes; " << created << " made by the scripts";
    if (failed)
        out << "; " << failed << " failed";
    out << ")";
    if (!classCounts.empty())
    {
        std::vector<std::pair<std::string, uint32_t>> sorted(classCounts.begin(), classCounts.end());
        std::stable_sort(sorted.begin(), sorted.end(), [](const auto& a, const auto& b) { return a.second > b.second; });
        out << "\n  by class:";
        for (const auto& [name, count] : sorted)
            out << " " << name << " " << count;
    }
    if (!mismatches.empty())
    {
        out << "\n  spawn states that didn't read to their end (the class's layout is off):";
        for (const auto& [name, mismatch] : mismatches)
            out << " " << name << " x" << mismatch.count << " (" << (mismatch.overrun ? "read past the end of " : "read ") << mismatch.read << " of "
                << mismatch.size << " bytes, e.g. " << mismatch.example << ")";
    }
    if (!unknownClasses.empty())
    {
        out << "\n  engine classes not ported (plain objects, their state's header only):";
        for (const auto& [name, count] : unknownClasses)
            out << " " << name << " x" << count;
    }
    return out.str();
}

std::string ALifeSimulator::Describe(uint16_t id) const
{
    const auto it = objects.find(id);
    if (it == objects.end())
        return std::string();
    const ServerDynamicObject* o = it->second.pointer;
    std::ostringstream out;
    out << o->nameReplace << " (" << o->sectionName << "): " << o->ClassName() << (it->second.script.is_valid() ? " through its script class" : "")
        << ", id " << o->id;
    if (o->parentId != 0xFFFF)
        out << " in " << o->parentId;
    out << ", position " << o->position.x << " " << o->position.y << " " << o->position.z << ", level vertex " << o->levelVertexId
        << ", game vertex " << o->gameVertexId << " (" << LevelName(engine.Graphs().Game() && engine.Graphs().Game()->ValidVertexId(o->gameVertexId)
            ? engine.Graphs().Game()->Vertices()[o->gameVertexId].levelId : 0xFF) << ")";
    if (o->storyId != 0xFFFFFFFFu)
        out << ", story id " << o->storyId;
    if (!o->iniString.empty())
        out << ", custom data " << o->iniString.size() << " chars";
    out << ", spawn version " << o->version << "/" << o->scriptVersion << ", state " << o->stateRead << "/" << o->stateSize;
    if (const auto* creature = dynamic_cast<const ServerCreatureAbstract*>(o))
        out << ", team/squad/group " << int(creature->team) << "/" << int(creature->squad) << "/" << int(creature->group) << ", health " << creature->health;
    if (const auto* monster = dynamic_cast<const ServerMonsterAbstract*>(o))
        out << ", squad object " << monster->groupId << ", smart terrain " << monster->smartTerrainId;
    if (const auto* group = dynamic_cast<const ServerOnlineOfflineGroup*>(o))
    {
        out << ", members";
        for (const auto& [memberId, member] : group->members)
            out << " " << memberId << (member ? " (" + member->nameReplace + ")" : "");
    }
    return out.str();
}

void ALifeDeleter::operator()(ALifeSimulator* simulator) const { delete simulator; }

std::string Engine::ALifeReport() const { return alife ? alife->Report() : std::string(); }

std::string Engine::ALifeDescribe(const std::string& idOrName) const
{
    if (!alife || idOrName.empty())
        return std::string();
    const bool numeric = std::all_of(idOrName.begin(), idOrName.end(), [](unsigned char c) { return std::isdigit(c) != 0; });
    if (numeric)
        return alife->Describe(static_cast<uint16_t>(std::atoi(idOrName.c_str())));
    const ServerDynamicObject* object = alife->ObjectByName(idOrName.c_str());
    return object ? alife->Describe(object->id) : std::string();
}

bool Engine::StartGame(std::string& error)
{
    // CALifeSimulator: the simulator exists before the scripts' start_game_callback (which sets
    // up the scripts' tables the server objects' classes use), then a new game's objects come from
    // all.spawn, the actor among them. Without a spawn file the actor alone is made.
    alife.reset();
    alife.reset(new ALifeSimulator(*this));
    std::unique_ptr<Ini> alifeLtx = OpenConfig("alife.ltx");
    const std::string* callback = alifeLtx->ReadString("alife", "start_game_callback");
    const bool ok = CallFunction(callback ? *callback : std::string("_G.start_game_callback"), error);
    if (const AllSpawn* spawns = Spawns())
        alife->SpawnNewObjects(*spawns);
    if (!alife->Actor())
    {
        std::string why;
        if (!alife->CreateObject("actor", Fvector(), ai::kInvalidVertex, ai::kInvalidGameVertex, 0xFFFF, &why))
            host.Log(LogLevel::Error, "The actor's server object: " + why);
    }
    return ok;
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
bool ValidObjectId(const ALifeSimulator*, uint16_t id) { return id != 0xFFFF; }
bool HasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return self->HasInfo(id, info); }
bool DontHasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return !self->HasInfo(id, info); }

// alife():create(section, position, level vertex, game vertex[, parent]): the new object as the
// scripts hold it (its script class instance), or nil with the reason logged.
luabind::object AlifeCreate(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex,
    uint16_t parent)
{
    std::string error;
    ServerDynamicObject* object = self->CreateObject(section ? section : "", position, levelVertex, gameVertex, parent, &error);
    if (!object)
    {
        self->GetEngine().Log(LogLevel::Error, "alife():create(" + std::string(section ? section : "nil") + "): " + error);
        return luabind::object();
    }
    return self->ScriptObject(object->id);
}

luabind::object AlifeCreateNoParent(ALifeSimulator* self, const char* section, const Fvector& position, uint32_t levelVertex, uint16_t gameVertex)
{
    return AlifeCreate(self, section, position, levelVertex, gameVertex, 0xFFFF);
}

void AlifeRelease(ALifeSimulator* self, ServerDynamicObject* object, bool)
{
    if (object)
        self->Release(object->id);
}

void AlifeReleaseOne(ALifeSimulator* self, ServerDynamicObject* object) { AlifeRelease(self, object, true); }

void AlifeSetSwitchOnline(ALifeSimulator* self, uint16_t id, bool value)
{
    if (ServerDynamicObject* object = self->Object(id))
        object->can_switch_online(value);
}

void AlifeSetSwitchOffline(ALifeSimulator* self, uint16_t id, bool value)
{
    if (ServerDynamicObject* object = self->Object(id))
        object->can_switch_offline(value);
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
            .def("valid_object_id", &ValidObjectId)
            .def("has_info", &HasInfo)
            .def("dont_has_info", &DontHasInfo)
            .def("create", &AlifeCreate)
            .def("create", &AlifeCreateNoParent)
            .def("release", &AlifeRelease)
            .def("release", &AlifeReleaseOne)
            .def("set_switch_online", &AlifeSetSwitchOnline)
            .def("set_switch_offline", &AlifeSetSwitchOffline)
            .def("switch_distance", (float (ALifeSimulator::*)() const)(&ALifeSimulator::SwitchDistance))
            .def("switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("set_switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("level_name", &ALifeSimulator::LevelName)
            .def("level_id", &ALifeSimulator::LevelId),

        def("alife", &GetALife)
    ];
}
} // namespace noolith::script
