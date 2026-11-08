// The A-Life simulator as the scripts see it, the parts ported so far: alife() (CALifeSimulator,
// OpenXRay xrGame/alife_simulator_script.cpp) with its object registry and the known info
// portions, and the server objects' base classes (xrServerEntities: CSE_Abstract, CSE_ALifeObject,
// CSE_ALifeDynamicObject with the script wrapper of xrServer_script_macroses.h), so the scripts'
// server classes (se_actor, se_stalker, se_smart_terrain, ...) are made, registered and called as
// X-Ray does; then the actor's line (xrServer_Objects_ALife_Monsters: cse_alife_dynamic_object_visual,
// cse_alife_creature_abstract, cse_alife_trader_abstract, cse_alife_creature_actor) with the
// members the scripts read. The classes between them and these come from lua_help.script
// (Catalogue.cpp), as do the members not ported yet (STATE_Read and the rest of the saves).

#include "Compiler.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ObjectFactory.h"
#include "ScriptCore.h"

#include <algorithm>
#include <cstdlib>

namespace noolith::script
{
ServerAbstract::ServerAbstract(const char* section) : sectionName(section ? section : "") {}

namespace
{
// A string of the section in system.ltx, or the default (READ_IF_EXISTS).
std::string SectionString(const char* section, const char* key, const char* fallback)
{
    Engine* engine = Engine::Current();
    Ini* ini = engine ? engine->SystemIni() : nullptr;
    const std::string* value = ini && section ? ini->ReadString(section, key) : nullptr;
    return value ? *value : fallback;
}
} // namespace

ServerDynamicObjectVisual::ServerDynamicObjectVisual(const char* section) : ServerDynamicObject(section)
{
    visualName = SectionString(section, "visual", "");
}

ServerCreatureActor::ServerCreatureActor(const char* section) : ServerCreatureAbstract(section)
{
    characterProfile = SectionString(section, "character_profile", "default");
    community = "actor";
}

// The script wrappers (xrServer_script_macroses.h): a script class deriving from a server class
// has its on_spawn, on_register ... called; the *_static forms are the C++ bases' own, for the
// scripts' cse_alife_creature_actor.on_register(self) calls.
template <class Base>
class DynamicWrapper : public Base, public luabind::wrap_base
{
public:
    explicit DynamicWrapper(const char* section) : Base(section) {}

    void on_spawn() override { luabind::call_member<void>(this, "on_spawn"); }
    static void on_spawn_static(Base* self) { self->Base::on_spawn(); }
    void on_before_register() override { luabind::call_member<void>(this, "on_before_register"); }
    static void on_before_register_static(Base* self) { self->Base::on_before_register(); }
    void on_register() override { luabind::call_member<void>(this, "on_register"); }
    static void on_register_static(Base* self) { self->Base::on_register(); }
    void on_unregister() override { luabind::call_member<void>(this, "on_unregister"); }
    static void on_unregister_static(Base* self) { self->Base::on_unregister(); }
    void switch_online() override { luabind::call_member<void>(this, "switch_online"); }
    static void switch_online_static(Base* self) { self->Base::switch_online(); }
    void switch_offline() override { luabind::call_member<void>(this, "switch_offline"); }
    static void switch_offline_static(Base* self) { self->Base::switch_offline(); }
    bool keep_saved_data_anyway() const override
    {
        return luabind::call_member<bool>(const_cast<DynamicWrapper*>(this), "keep_saved_data_anyway");
    }
    static bool keep_saved_data_anyway_static(const Base* self) { return self->Base::keep_saved_data_anyway(); }
};

template <class Base>
class CreatureWrapper : public DynamicWrapper<Base>
{
public:
    explicit CreatureWrapper(const char* section) : DynamicWrapper<Base>(section) {}

    void on_death(ServerAbstract* killer) override { luabind::call_member<void>(this, "on_death", killer); }
    static void on_death_static(Base* self, ServerAbstract* killer) { self->Base::on_death(killer); }
};

using DynamicObjectWrapper = DynamicWrapper<ServerDynamicObject>;

// The virtuals of cse_alife_dynamic_object, defined on each class with its own wrapper.
#define NOOLITH_DYNAMIC_OBJECT_DEFS(T, W)                                                                  \
    .def("on_spawn", &T::on_spawn, &W::on_spawn_static)                                                    \
        .def("on_before_register", &T::on_before_register, &W::on_before_register_static)                  \
        .def("on_register", &T::on_register, &W::on_register_static)                                       \
        .def("on_unregister", &T::on_unregister, &W::on_unregister_static)                                 \
        .def("switch_online", &T::switch_online, &W::switch_online_static)                                 \
        .def("switch_offline", &T::switch_offline, &W::switch_offline_static)                              \
        .def("keep_saved_data_anyway", &T::keep_saved_data_anyway, &W::keep_saved_data_anyway_static)
#define NOOLITH_CREATURE_DEFS(T, W) .def("on_death", &T::on_death, &W::on_death_static)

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

luabind::object ALifeSimulator::ScriptObject(uint16_t id) const
{
    auto it = objects.find(id);
    return it == objects.end() ? luabind::object() : it->second.script;
}

ServerDynamicObject* ALifeSimulator::Create(const std::string& section, uint16_t id, const std::string& nameReplace)
{
    // CObjectFactory::server_object: the script server class registered for the section's class.
    Ini* ini = engine.SystemIni();
    const std::string* classText = ini ? ini->ReadString(section, "class") : nullptr;
    if (!classText)
    {
        engine.Log(LogLevel::Error, "alife: no class for section " + section);
        return nullptr;
    }
    const uint64_t clsid = MakeClsid(*classText);
    const ObjectFactory::Item* item = engine.Factory().Find(clsid);
    if (!item || !item->script || !item->server.is_valid())
    {
        // An engine server class (C++ in X-Ray) not ported yet.
        engine.ReportMissing("server class of " + *classText);
        return nullptr;
    }
    luabind::object instance;
    try
    {
        luabind::object serverClass = item->server;
        instance = serverClass(section.c_str());
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "alife: " + item->serverClass + "(" + section + "): " + e.what());
        return nullptr;
    }
    ServerDynamicObject* object = luabind::object_cast_nothrow<ServerDynamicObject*>(instance, static_cast<ServerDynamicObject*>(nullptr));
    if (!object)
    {
        engine.Log(LogLevel::Error, "alife: " + item->serverClass + " isn't a cse_alife_dynamic_object");
        return nullptr;
    }
    object->id = id;
    object->nameReplace = nameReplace;
    object->scriptClsid = engine.Factory().ScriptClsid(clsid);
    objects[id] = Entry{instance, object};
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

bool ALifeSimulator::Register(ServerDynamicObject* object)
{
    // CALifeSimulatorBase::register_object, then the object's on_spawn as a new game's spawn does it.
    PlaceOnGraphs(object);
    try
    {
        object->on_before_register();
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

void ALifeDeleter::operator()(ALifeSimulator* simulator) const { delete simulator; }

bool Engine::StartGame(std::string& error)
{
    // CALifeSimulator: the simulator exists before the scripts' start_game_callback, then a new
    // game's objects come in. All.spawn isn't read here yet: the actor comes in on its own.
    alife.reset();
    alife.reset(new ALifeSimulator(*this));
    std::unique_ptr<Ini> alifeLtx = OpenConfig("alife.ltx");
    const std::string* callback = alifeLtx->ReadString("alife", "start_game_callback");
    const bool ok = CallFunction(callback ? *callback : std::string("_G.start_game_callback"), error);
    if (ServerDynamicObject* actor = alife->Create("actor", 0, "actor"))
        alife->Register(actor);
    return ok;
}

namespace
{
ALifeSimulator* GetALife(lua_State* L)
{
    Engine* engine = Engine::Get(L);
    return engine ? engine->ALife() : nullptr;
}

const char* AbstractName(const ServerAbstract* self) { return self->nameReplace.c_str(); }
const char* AbstractSection(const ServerAbstract* self) { return self->sectionName.c_str(); }

ServerDynamicObject* AlifeObject(const ALifeSimulator* self, uint16_t id) { return self->Object(id); }
ServerDynamicObject* AlifeObjectNoAssert(const ALifeSimulator* self, uint16_t id, bool) { return self->Object(id); }
ServerDynamicObject* AlifeObjectByName(const ALifeSimulator* self, const char* name) { return self->ObjectByName(name); }
bool ValidObjectId(const ALifeSimulator*, uint16_t id) { return id != 0xFFFF; }
bool HasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return self->HasInfo(id, info); }
bool DontHasInfo(const ALifeSimulator* self, uint16_t id, const char* info) { return !self->HasInfo(id, info); }

const char* TraderProfile(const ServerTraderAbstract* self) { return self->characterProfile.c_str(); }
const char* TraderCommunity(const ServerTraderAbstract* self) { return self->community.c_str(); }
int TraderRank(const ServerTraderAbstract* self) { return self->rank; }
int TraderReputation(const ServerTraderAbstract* self) { return self->reputation; }
} // namespace

void ExportALife(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();
    module(L)
    [
        class_<ServerAbstract>("cse_abstract")
            .def_readonly("id", &ServerAbstract::id)
            .def_readonly("parent_id", &ServerAbstract::parentId)
            .def_readonly("script_version", &ServerAbstract::scriptVersion)
            .def_readwrite("position", &ServerAbstract::position)
            .def_readwrite("angle", &ServerAbstract::angle)
            .def("name", &AbstractName)
            .def("section_name", &AbstractSection)
            .def("clsid", &ServerAbstract::clsid),

        class_<ServerALifeObject, bases<ServerAbstract>>("cse_alife_object")
            .def(constructor<const char*>())
            .def_readonly("online", &ServerALifeObject::online)
            .def_readwrite("m_level_vertex_id", &ServerALifeObject::levelVertexId)
            .def_readwrite("m_game_vertex_id", &ServerALifeObject::gameVertexId)
            .def_readonly("m_story_id", &ServerALifeObject::storyId)
            .def("can_switch_online", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::can_switch_online))
            .def("can_switch_online", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::can_switch_online))
            .def("can_switch_offline", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::can_switch_offline))
            .def("can_switch_offline", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::can_switch_offline))
            .def("interactive", &ServerALifeObject::interactive)
            .def("used_ai_locations", &ServerALifeObject::used_ai_locations)
            .def("use_ai_locations", &ServerALifeObject::use_ai_locations)
            .def("visible_for_map", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::visible_for_map))
            .def("visible_for_map", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::visible_for_map))
            .def("can_save", &ServerALifeObject::can_save)
            .def("move_offline", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::move_offline))
            .def("move_offline", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::move_offline)),

        class_<ServerDynamicObject, bases<ServerALifeObject>, default_holder, DynamicObjectWrapper>("cse_alife_dynamic_object")
            .def(constructor<const char*>())
            NOOLITH_DYNAMIC_OBJECT_DEFS(ServerDynamicObject, DynamicObjectWrapper),

        class_<ServerVisual>("cse_visual"),

        class_<ServerDynamicObjectVisual, bases<ServerDynamicObject, ServerVisual>, default_holder, DynamicWrapper<ServerDynamicObjectVisual>>(
            "cse_alife_dynamic_object_visual")
            .def(constructor<const char*>())
            NOOLITH_DYNAMIC_OBJECT_DEFS(ServerDynamicObjectVisual, DynamicWrapper<ServerDynamicObjectVisual>),

        class_<ServerCreatureAbstract, bases<ServerDynamicObjectVisual>, default_holder, CreatureWrapper<ServerCreatureAbstract>>(
            "cse_alife_creature_abstract")
            .def(constructor<const char*>())
            .def_readwrite("team", &ServerCreatureAbstract::team)
            .def_readwrite("squad", &ServerCreatureAbstract::squad)
            .def_readwrite("group", &ServerCreatureAbstract::group)
            .def("g_team", &ServerCreatureAbstract::g_team)
            .def("g_squad", &ServerCreatureAbstract::g_squad)
            .def("g_group", &ServerCreatureAbstract::g_group)
            .def("alive", &ServerCreatureAbstract::alive)
            .def("health", &ServerCreatureAbstract::get_health)
            NOOLITH_DYNAMIC_OBJECT_DEFS(ServerCreatureAbstract, CreatureWrapper<ServerCreatureAbstract>)
            NOOLITH_CREATURE_DEFS(ServerCreatureAbstract, CreatureWrapper<ServerCreatureAbstract>),

        class_<ServerTraderAbstract>("cse_alife_trader_abstract")
            .def("profile_name", &TraderProfile)
            .def("community", &TraderCommunity)
            .def("rank", &TraderRank)
            .def("reputation", &TraderReputation),

        class_<ServerPhSkeleton>("cse_ph_skeleton"),

        class_<ServerCreatureActor, bases<ServerCreatureAbstract, ServerTraderAbstract, ServerPhSkeleton>, default_holder,
            CreatureWrapper<ServerCreatureActor>>("cse_alife_creature_actor")
            .def(constructor<const char*>())
            NOOLITH_DYNAMIC_OBJECT_DEFS(ServerCreatureActor, CreatureWrapper<ServerCreatureActor>)
            NOOLITH_CREATURE_DEFS(ServerCreatureActor, CreatureWrapper<ServerCreatureActor>),

        class_<ALifeSimulator>("alife_simulator")
            .def("actor", &ALifeSimulator::Actor)
            .def("object", &AlifeObject)
            .def("object", &AlifeObjectNoAssert)
            .def("object", &AlifeObjectByName)
            .def("valid_object_id", &ValidObjectId)
            .def("has_info", &HasInfo)
            .def("dont_has_info", &DontHasInfo)
            .def("switch_distance", (float (ALifeSimulator::*)() const)(&ALifeSimulator::SwitchDistance))
            .def("switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("set_switch_distance", (void (ALifeSimulator::*)(float))(&ALifeSimulator::SwitchDistance))
            .def("level_name", &ALifeSimulator::LevelName)
            .def("level_id", &ALifeSimulator::LevelId),

        def("alife", &GetALife)
    ];
}
} // namespace noolith::script
