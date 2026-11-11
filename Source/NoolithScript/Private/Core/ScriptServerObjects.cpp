// The server entities as the scripts see them (OpenXRay xrServerEntities/*_script*.cpp and
// xrServer_script_macroses.h): net_packet, CALifeSmartTerrainTask and the cse_* classes, each with
// the virtual functions X-Ray lets a script class override (a script class derives from them, as
// se_stalker from cse_alife_human_stalker, and the engine's calls reach its overrides).

#include "Compiler.h"

#include "ALife.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ServerObjects.h"

namespace noolith::script
{
namespace
{
// CSE_SmartCover::set_available_loopholes: the table of loophole names to whether they're open.
void SetAvailableLoopholes(ServerSmartCover* self, luabind::object table)
{
    self->availableLoopholes.clear();
    if (luabind::type(table) != LUA_TTABLE)
        return;
    lua_State* L = table.interpreter();
    table.push(L);
    lua_pushnil(L);
    while (lua_next(L, -2) != 0)
    {
        if (lua_type(L, -2) == LUA_TSTRING)
            self->availableLoopholes.emplace_back(lua_tostring(L, -2), lua_toboolean(L, -1) != 0);
        lua_pop(L, 1);
    }
    lua_pop(L, 1);
}

// CWrapperAbstract*: every virtual function goes to the script object (luabind finds the script's
// override, else the C++ one through the _static default).
template <class T>
class ServerWrapper : public T, public luabind::wrap_base
{
public:
    explicit ServerWrapper(const char* section) : T(section) {}

    void STATE_Read(NetPacket& p, uint16_t size) override { luabind::call_member<void>(this, "STATE_Read", &p, size); }
    static void STATE_Read_static(T* self, NetPacket* p, uint16_t size) { self->T::STATE_Read(*p, size); }
    void STATE_Write(NetPacket& p) override { luabind::call_member<void>(this, "STATE_Write", &p); }
    static void STATE_Write_static(T* self, NetPacket* p) { self->T::STATE_Write(*p); }
    ServerAbstract* init() override { return luabind::call_member<ServerAbstract*>(this, "init"); }
    static ServerAbstract* init_static(T* self) { return self->T::init(); }

    bool used_ai_locations() const override { return luabind::call_member<bool>(Self(), "used_ai_locations"); }
    static bool used_ai_locations_static(const T* self) { return self->T::used_ai_locations(); }
    bool can_save() const override { return luabind::call_member<bool>(Self(), "can_save"); }
    static bool can_save_static(const T* self) { return self->T::can_save(); }
    bool can_switch_online() const override { return luabind::call_member<bool>(Self(), "can_switch_online"); }
    static bool can_switch_online_static(const T* self) { return self->T::can_switch_online(); }
    bool can_switch_offline() const override { return luabind::call_member<bool>(Self(), "can_switch_offline"); }
    static bool can_switch_offline_static(const T* self) { return self->T::can_switch_offline(); }
    bool interactive() const override { return luabind::call_member<bool>(Self(), "interactive"); }
    static bool interactive_static(const T* self) { return self->T::interactive(); }

    void on_spawn() override { luabind::call_member<void>(this, "on_spawn"); }
    static void on_spawn_static(T* self) { self->T::on_spawn(); }
    void on_before_register() override { luabind::call_member<void>(this, "on_before_register"); }
    static void on_before_register_static(T* self) { self->T::on_before_register(); }
    void on_register() override { luabind::call_member<void>(this, "on_register"); }
    static void on_register_static(T* self) { self->T::on_register(); }
    void on_unregister() override { luabind::call_member<void>(this, "on_unregister"); }
    static void on_unregister_static(T* self) { self->T::on_unregister(); }
    bool keep_saved_data_anyway() const override { return luabind::call_member<bool>(Self(), "keep_saved_data_anyway"); }
    static bool keep_saved_data_anyway_static(const T* self) { return self->T::keep_saved_data_anyway(); }
    void switch_online() override { luabind::call_member<void>(this, "switch_online"); }
    static void switch_online_static(T* self) { self->T::switch_online(); }
    void switch_offline() override { luabind::call_member<void>(this, "switch_offline"); }
    static void switch_offline_static(T* self) { self->T::switch_offline(); }

    void update() override { luabind::call_member<void>(this, "update"); }
    static void update_static(T* self) { self->T::update(); }

    uint8_t g_team() override { return luabind::call_member<uint8_t>(this, "g_team"); }
    static uint8_t g_team_static(T* self) { return self->T::g_team(); }
    uint8_t g_squad() override { return luabind::call_member<uint8_t>(this, "g_squad"); }
    static uint8_t g_squad_static(T* self) { return self->T::g_squad(); }
    uint8_t g_group() override { return luabind::call_member<uint8_t>(this, "g_group"); }
    static uint8_t g_group_static(T* self) { return self->T::g_group(); }
    void on_death(ServerAbstract* killer) override { luabind::call_member<void>(this, "on_death", killer); }
    static void on_death_static(T* self, ServerAbstract* killer) { self->T::on_death(killer); }

    void smart_touch(ServerMonsterAbstract* m) override { luabind::call_member<void>(this, "smart_touch", m); }
    static void smart_touch_static(T* self, ServerMonsterAbstract* m) { self->T::smart_touch(m); }
    bool enabled(ServerMonsterAbstract* m) const override { return luabind::call_member<bool>(Self(), "enabled", m); }
    static bool enabled_static(const T* self, ServerMonsterAbstract* m) { return self->T::enabled(m); }
    float suitable(ServerMonsterAbstract* m) const override { return luabind::call_member<float>(Self(), "suitable", m); }
    static float suitable_static(const T* self, ServerMonsterAbstract* m) { return self->T::suitable(m); }
    void register_npc(ServerMonsterAbstract* m) override { luabind::call_member<void>(this, "register_npc", m); }
    static void register_npc_static(T* self, ServerMonsterAbstract* m) { self->T::register_npc(m); }
    void unregister_npc(ServerMonsterAbstract* m) override { luabind::call_member<void>(this, "unregister_npc", m); }
    static void unregister_npc_static(T* self, ServerMonsterAbstract* m) { self->T::unregister_npc(m); }
    SmartTerrainTask* task(ServerMonsterAbstract* m) override { return luabind::call_member<SmartTerrainTask*>(this, "task", m); }
    static SmartTerrainTask* task_static(T* self, ServerMonsterAbstract* m) { return self->T::task(m); }
    float detect_probability() override { return luabind::call_member<float>(this, "detect_probability"); }
    static float detect_probability_static(T* self) { return self->T::detect_probability(); }

    SmartTerrainTask* get_current_task() override { return luabind::call_member<SmartTerrainTask*>(this, "get_current_task"); }
    static SmartTerrainTask* get_current_task_static(T* self) { return self->T::get_current_task(); }

    bool bfUseful() override { return luabind::call_member<bool>(this, "bfUseful"); }
    static bool bfUseful_static(T* self) { return self->T::bfUseful(); }

private:
    ServerWrapper* Self() const { return const_cast<ServerWrapper*>(this); }
};

template <class T>
using W = ServerWrapper<T>;

// luabind_virtual_* of xrServer_script_macroses.h
#define NOOLITH_ABSTRACT(T)                                                     \
    .def(luabind::constructor<const char*>())                                  \
        .def("STATE_Read", &T::STATE_Read, &W<T>::STATE_Read_static)           \
        .def("STATE_Write", &T::STATE_Write, &W<T>::STATE_Write_static)        \
        .def("init", &T::init, &W<T>::init_static)

#define NOOLITH_ALIFE(T)                                                                          \
    NOOLITH_ABSTRACT(T)                                                                           \
        .def("can_switch_online", &T::can_switch_online, &W<T>::can_switch_online_static)         \
        .def("can_switch_online", &ServerALifeObject::set_switch_online)                          \
        .def("can_switch_offline", &T::can_switch_offline, &W<T>::can_switch_offline_static)      \
        .def("can_switch_offline", &ServerALifeObject::set_switch_offline)                        \
        .def("interactive", &T::interactive, &W<T>::interactive_static)                           \
        .def("used_ai_locations", &T::used_ai_locations, &W<T>::used_ai_locations_static)         \
        .def("can_save", &T::can_save, &W<T>::can_save_static)

#define NOOLITH_DYNAMIC(T)                                                                                 \
    NOOLITH_ALIFE(T)                                                                                       \
        .def("on_spawn", &T::on_spawn, &W<T>::on_spawn_static)                                             \
        .def("on_before_register", &T::on_before_register, &W<T>::on_before_register_static)               \
        .def("on_register", &T::on_register, &W<T>::on_register_static)                                    \
        .def("on_unregister", &T::on_unregister, &W<T>::on_unregister_static)                              \
        .def("keep_saved_data_anyway", &T::keep_saved_data_anyway, &W<T>::keep_saved_data_anyway_static)   \
        .def("switch_online", &T::switch_online, &W<T>::switch_online_static)                              \
        .def("switch_offline", &T::switch_offline, &W<T>::switch_offline_static)

#define NOOLITH_CREATURE(T)                                         \
    NOOLITH_DYNAMIC(T)                                              \
        .def("g_team", &T::g_team, &W<T>::g_team_static)            \
        .def("g_squad", &T::g_squad, &W<T>::g_squad_static)         \
        .def("g_group", &T::g_group, &W<T>::g_group_static)         \
        .def("on_death", &T::on_death, &W<T>::on_death_static)

#define NOOLITH_MONSTER(T) NOOLITH_CREATURE(T).def("update", &T::update, &W<T>::update_static)

#define NOOLITH_ZONE(T)                                                                        \
    NOOLITH_DYNAMIC(T)                                                                         \
        .def("update", &T::update, &W<T>::update_static)                                       \
        .def("smart_touch", &T::smart_touch, &W<T>::smart_touch_static)                        \
        .def("enabled", &T::enabled, &W<T>::enabled_static)                                    \
        .def("suitable", &T::suitable, &W<T>::suitable_static)                                 \
        .def("register_npc", &T::register_npc, &W<T>::register_npc_static)                     \
        .def("unregister_npc", &T::unregister_npc, &W<T>::unregister_npc_static)               \
        .def("task", &T::task, &W<T>::task_static)                                             \
        .def("detect_probability", &T::detect_probability, &W<T>::detect_probability_static)

#define NOOLITH_GROUP(T)                                                                 \
    NOOLITH_DYNAMIC(T)                                                                   \
        .def("update", &T::update, &W<T>::update_static)                                 \
        .def("get_current_task", &T::get_current_task, &W<T>::get_current_task_static)

#define NOOLITH_ITEM(T) NOOLITH_DYNAMIC(T).def("bfUseful", &T::bfUseful, &W<T>::bfUseful_static)

template <class T, class... Bases>
using ServerClass = luabind::class_<T, luabind::bases<Bases...>, luabind::default_holder, W<T>>;

// cse_abstract's spawn_ini(): the object's custom data as an ini_file, kept with the object.
luabind::object SpawnIni(lua_State* L, ServerAbstract* self)
{
    if (!self->spawnIni)
    {
        luabind::object ini = luabind::call_function<luabind::object>(L, "create_ini_file", self->customData.c_str());
        self->spawnIni = std::make_shared<luabind::object>(ini);
    }
    return *static_cast<luabind::object*>(self->spawnIni.get());
}

float CreatureHealth(const ServerCreatureAbstract* self) { return self->health; }

// cse_alife_monster_abstract:force_set_goodwill(goodwill, to): RELATION_REGISTRY::ForceSetGoodwill,
// the personal goodwill set so the general one comes to goodwill.
void ForceSetGoodwill(lua_State* L, ServerMonsterAbstract* self, int goodwill, uint16_t to)
{
    Engine* engine = Engine::Get(L);
    ALifeSimulator* a = engine ? engine->ALife() : nullptr;
    if (!a || !self)
        return;
    const int community = a->CommunityOf(self->id);
    a->SetGoodwill(self->id, to, goodwill - a->CommunityGoodwill(community, to) - a->CommunityTable().Relation(community, a->CommunityOf(to)));
}
uint8_t PacketU8(NetPacket* p) { return p->r_u8(); }
Fvector PacketVec3(NetPacket* p) { return p->r_vec3(); }

// sim_squad_scripted:squad_members(): an iterator over {id = member id, object = its server object}.
int SquadMembersIterator(lua_State* L)
{
    const int index = static_cast<int>(lua_tointeger(L, lua_upvalueindex(2)));
    lua_rawgeti(L, lua_upvalueindex(1), index);
    lua_pushinteger(L, index + 1);
    lua_replace(L, lua_upvalueindex(2));
    return 1;
}

luabind::object SquadMembers(lua_State* L, ServerOnlineOfflineGroup* group)
{
    Engine* engine = Engine::Get(L);
    ALifeSimulator* alife = engine ? engine->ALife() : nullptr;
    lua_newtable(L);
    int i = 1;
    for (uint16_t id : group->members)
    {
        lua_newtable(L);
        lua_pushinteger(L, id);
        lua_setfield(L, -2, "id");
        if (alife)
        {
            alife->ScriptObject(id).push(L);
            lua_setfield(L, -2, "object");
        }
        lua_rawseti(L, -2, i++);
    }
    lua_pushinteger(L, 1);
    lua_pushcclosure(L, &SquadMembersIterator, 2);
    luabind::object iterator(luabind::from_stack(L, -1));
    lua_pop(L, 1);
    return iterator;
}
} // namespace

void ExportServerObjects(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    lua_State* L = engine.State();
    module(L)
    [
        class_<NetPacket>("net_packet")
            .def(constructor<>())
            .def("w_begin", &NetPacket::w_begin)
            .def("w_tell", &NetPacket::w_tell)
            .def("w_vec3", &NetPacket::w_vec3)
            .def("w_float", &NetPacket::w_float)
            .def("w_u64", &NetPacket::w_u64)
            .def("w_s64", &NetPacket::w_s64)
            .def("w_u32", &NetPacket::w_u32)
            .def("w_s32", &NetPacket::w_s32)
            .def("w_u16", &NetPacket::w_u16)
            .def("w_s16", &NetPacket::w_s16)
            .def("w_u8", &NetPacket::w_u8)
            .def("w_bool", &NetPacket::w_bool)
            .def("w_float_q16", &NetPacket::w_float_q16)
            .def("w_float_q8", &NetPacket::w_float_q8)
            .def("w_angle16", &NetPacket::w_angle16)
            .def("w_angle8", &NetPacket::w_angle8)
            .def("w_dir", &NetPacket::w_dir)
            .def("w_sdir", &NetPacket::w_sdir)
            .def("w_stringZ", &NetPacket::w_stringZ)
            .def("w_chunk_open8", &NetPacket::w_chunk_open8, out_value<2>())
            .def("w_chunk_close8", &NetPacket::w_chunk_close8)
            .def("w_chunk_open16", &NetPacket::w_chunk_open16, out_value<2>())
            .def("w_chunk_close16", &NetPacket::w_chunk_close16)
            .def("r_seek", &NetPacket::r_seek)
            .def("r_tell", &NetPacket::r_tell)
            .def("r_vec3", (void (NetPacket::*)(Fvector&))(&NetPacket::r_vec3), pure_out_value<2>())
            .def("r_bool", &NetPacket::r_bool)
            .def("r_float", &NetPacket::r_float)
            .def("r_u64", &NetPacket::r_u64)
            .def("r_s64", &NetPacket::r_s64)
            .def("r_u32", &NetPacket::r_u32)
            .def("r_s32", &NetPacket::r_s32)
            .def("r_u16", &NetPacket::r_u16)
            .def("r_s16", &NetPacket::r_s16)
            .def("r_u8", &NetPacket::r_u8)
            .def("r_s8", &NetPacket::r_s8)
            .def("r_float_q16", &NetPacket::r_float_q16)
            .def("r_float_q8", &NetPacket::r_float_q8)
            .def("r_angle16", &NetPacket::r_angle16)
            .def("r_angle8", &NetPacket::r_angle8)
            .def("r_dir", &NetPacket::r_dir)
            .def("r_sdir", &NetPacket::r_sdir)
            .def("r_stringZ", &NetPacket::r_stringZ_script)
            .def("r_elapsed", &NetPacket::r_elapsed)
            .def("r_advance", &NetPacket::r_advance)
            .def("r_eof", &NetPacket::r_eof),

        class_<MonsterBrain>("CALifeMonsterBrain")
            .def("can_choose_alife_tasks", &MonsterBrain::can_choose_alife_tasks)
            .def("update", &MonsterBrain::update),
        class_<HumanBrain, MonsterBrain>("CALifeHumanBrain"),

        class_<SmartTerrainTask>("CALifeSmartTerrainTask")
            .def(constructor<uint16_t, uint32_t>())
            .def(constructor<const char*, uint32_t>())
            .def(constructor<const char*>())
            .def("game_vertex_id", &SmartTerrainTask::game_vertex_id)
            .def("level_vertex_id", &SmartTerrainTask::level_vertex_id)
            .def("position", &SmartTerrainTask::position),

        ServerClass<ServerAbstract>("cse_abstract")
            NOOLITH_ABSTRACT(ServerAbstract)
            .def_readonly("id", &ServerAbstract::id)
            .def_readonly("parent_id", &ServerAbstract::parentId)
            .def_readonly("script_version", &ServerAbstract::scriptVersion)
            .def_readwrite("position", &ServerAbstract::position)
            .def_readwrite("angle", &ServerAbstract::angle)
            .def("name", &ServerAbstract::name)
            .def("section_name", &ServerAbstract::section_name)
            .def("clsid", &ServerAbstract::clsid)
            .def("spawn_ini", &SpawnIni)
            .def("UPDATE_Read", &ServerAbstract::UPDATE_Read)
            .def("UPDATE_Write", &ServerAbstract::UPDATE_Write),

        ServerClass<ServerALifeObject, ServerAbstract>("cse_alife_object")
            NOOLITH_ALIFE(ServerALifeObject)
            .def_readonly("online", &ServerALifeObject::online)
            .def_readwrite("m_level_vertex_id", &ServerALifeObject::levelVertexId)
            .def_readwrite("m_game_vertex_id", &ServerALifeObject::gameVertexId)
            .def_readonly("m_story_id", &ServerALifeObject::storyId)
            .def("use_ai_locations", &ServerALifeObject::use_ai_locations)
            .def("move_offline", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::move_offline))
            .def("move_offline", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::move_offline))
            .def("visible_for_map", (bool (ServerALifeObject::*)() const)(&ServerALifeObject::visible_for_map))
            .def("visible_for_map", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::visible_for_map)),

        ServerClass<ServerDynamicObject, ServerALifeObject>("cse_alife_dynamic_object") NOOLITH_DYNAMIC(ServerDynamicObject),
        ServerClass<ServerDynamicObjectVisual, ServerDynamicObject>("cse_alife_dynamic_object_visual") NOOLITH_DYNAMIC(ServerDynamicObjectVisual),

        class_<ServerTraderAbstract>("cse_alife_trader_abstract")
            .def("community", &ServerTraderAbstract::community)
            .def("profile_name", &ServerTraderAbstract::profile_name)
            .def("set_profile_name", &ServerTraderAbstract::set_profile_name)
            .def("character_name", &ServerTraderAbstract::character_name)
            .def("set_character_name", &ServerTraderAbstract::set_character_name)
            .def("rank", &ServerTraderAbstract::rank)
            .def("set_rank", &ServerTraderAbstract::set_rank)
            .def("reputation", &ServerTraderAbstract::reputation)
            .def("character_icon", &ServerTraderAbstract::character_icon),

        ServerClass<ServerCreatureAbstract, ServerDynamicObjectVisual>("cse_alife_creature_abstract")
            NOOLITH_CREATURE(ServerCreatureAbstract)
            .def("health", &CreatureHealth)
            .def("alive", &ServerCreatureAbstract::alive)
            .def_readwrite("team", &ServerCreatureAbstract::team)
            .def_readwrite("squad", &ServerCreatureAbstract::squad)
            .def_readwrite("group", &ServerCreatureAbstract::group)
            .def_readwrite("o_torso", &ServerCreatureAbstract::torso),

        ServerClass<ServerMonsterAbstract, ServerCreatureAbstract>("cse_alife_monster_abstract")
            NOOLITH_MONSTER(ServerMonsterAbstract)
            .def("brain", &ServerMonsterAbstract::brain)
            .def("force_set_goodwill", &ForceSetGoodwill)
            .def_readwrite("m_smart_terrain_id", &ServerMonsterAbstract::smartTerrainId)
            .def("smart_terrain_id", &ServerMonsterAbstract::smart_terrain_id)
            .def("clear_smart_terrain", &ServerMonsterAbstract::clear_smart_terrain)
            .def_readonly("group_id", &ServerMonsterAbstract::groupId)
            .def("kill", &ServerMonsterAbstract::kill)
            .def("has_detector", &ServerMonsterAbstract::has_detector)
            .def("smart_terrain_task_activate", &ServerMonsterAbstract::smart_terrain_task_activate)
            .def("smart_terrain_task_deactivate", &ServerMonsterAbstract::smart_terrain_task_deactivate)
            .def("rank", &ServerMonsterAbstract::monster_rank)
            .def("travel_speed", (float (ServerMonsterAbstract::*)() const)(&ServerMonsterAbstract::travel_speed))
            .def("travel_speed", (void (ServerMonsterAbstract::*)(float))(&ServerMonsterAbstract::travel_speed))
            .def("current_level_travel_speed", (float (ServerMonsterAbstract::*)() const)(&ServerMonsterAbstract::current_level_travel_speed))
            .def("current_level_travel_speed", (void (ServerMonsterAbstract::*)(float))(&ServerMonsterAbstract::current_level_travel_speed)),

        ServerClass<ServerHumanAbstract, ServerMonsterAbstract, ServerTraderAbstract>("cse_alife_human_abstract")
            NOOLITH_MONSTER(ServerHumanAbstract)
            .def("brain", &ServerHumanAbstract::human_brain)
            // CSE_ALifeHumanAbstract's bases put the trader first: its rank is the person's.
            .def("rank", +[](const ServerHumanAbstract* human) { return human->rank(); }),
        ServerClass<ServerHumanStalker, ServerHumanAbstract>("cse_alife_human_stalker") NOOLITH_MONSTER(ServerHumanStalker),
        ServerClass<ServerMonsterBase, ServerMonsterAbstract>("cse_alife_monster_base") NOOLITH_MONSTER(ServerMonsterBase),
        ServerClass<ServerTrader, ServerDynamicObjectVisual, ServerTraderAbstract>("cse_alife_trader") NOOLITH_DYNAMIC(ServerTrader),
        ServerClass<ServerCreatureActor, ServerCreatureAbstract, ServerTraderAbstract>("cse_alife_creature_actor") NOOLITH_CREATURE(ServerCreatureActor),
        ServerClass<ServerCreatureCrow, ServerCreatureAbstract>("cse_alife_creature_crow") NOOLITH_CREATURE(ServerCreatureCrow),

        ServerClass<ServerSpaceRestrictor, ServerDynamicObject>("cse_alife_space_restrictor") NOOLITH_DYNAMIC(ServerSpaceRestrictor),
        ServerClass<ServerSmartZone, ServerSpaceRestrictor>("cse_alife_smart_zone") NOOLITH_ZONE(ServerSmartZone),
        ServerClass<ServerLevelChanger, ServerSpaceRestrictor>("cse_alife_level_changer") NOOLITH_DYNAMIC(ServerLevelChanger),
        ServerClass<ServerCustomZone, ServerSpaceRestrictor>("cse_custom_zone") NOOLITH_DYNAMIC(ServerCustomZone),
        ServerClass<ServerAnomalousZone, ServerCustomZone>("cse_anomalous_zone") NOOLITH_ZONE(ServerAnomalousZone),
        ServerClass<ServerZoneVisual, ServerAnomalousZone>("cse_zone_visual") NOOLITH_ZONE(ServerZoneVisual),
        ServerClass<ServerTorridZone, ServerCustomZone>("cse_torrid_zone") NOOLITH_ZONE(ServerTorridZone),

        ServerClass<ServerOnlineOfflineGroup, ServerDynamicObject>("cse_alife_online_offline_group")
            NOOLITH_GROUP(ServerOnlineOfflineGroup)
            .def("register_member", &ServerOnlineOfflineGroup::register_member)
            .def("unregister_member", &ServerOnlineOfflineGroup::unregister_member)
            .def("commander_id", &ServerOnlineOfflineGroup::commander_id)
            .def("squad_members", &SquadMembers)
            .def("npc_count", &ServerOnlineOfflineGroup::npc_count)
            .def("add_location_type", &ServerOnlineOfflineGroup::add_location_type)
            .def("clear_location_types", &ServerOnlineOfflineGroup::clear_location_types)
            .def("force_change_position", &ServerOnlineOfflineGroup::force_change_position)
            .def("force_change_game_vertex_id", &ServerOnlineOfflineGroup::force_change_game_vertex_id),

        ServerClass<ServerSmartCover, ServerDynamicObject>("cse_smart_cover")
            NOOLITH_ZONE(ServerSmartCover)
            .def("description", &ServerSmartCover::description)
            .def("set_available_loopholes", &SetAvailableLoopholes),

        ServerClass<ServerObjectPhysic, ServerDynamicObjectVisual>("cse_alife_object_physic") NOOLITH_DYNAMIC(ServerObjectPhysic),
        ServerClass<ServerHangingLamp, ServerDynamicObjectVisual>("cse_alife_object_hanging_lamp") NOOLITH_DYNAMIC(ServerHangingLamp),
        ServerClass<ServerHelicopter, ServerDynamicObjectVisual>("cse_alife_helicopter") NOOLITH_DYNAMIC(ServerHelicopter),
        ServerClass<ServerCar, ServerDynamicObjectVisual>("cse_alife_car") NOOLITH_DYNAMIC(ServerCar),
        ServerClass<ServerInventoryBox, ServerDynamicObjectVisual>("cse_alife_inventory_box") NOOLITH_DYNAMIC(ServerInventoryBox),
        ServerClass<ServerObjectBreakable, ServerDynamicObjectVisual>("cse_alife_object_breakable") NOOLITH_DYNAMIC(ServerObjectBreakable),
        ServerClass<ServerObjectClimable, ServerDynamicObject>("cse_alife_object_climable") NOOLITH_DYNAMIC(ServerObjectClimable),

        ServerClass<ServerItem, ServerDynamicObjectVisual>("cse_alife_item")
            NOOLITH_ITEM(ServerItem)
            .def("has_upgrade", &ServerItem::has_upgrade)
            .def("add_upgrade", &ServerItem::add_upgrade),
        ServerClass<ServerItemTorch, ServerItem>("cse_alife_item_torch") NOOLITH_ITEM(ServerItemTorch),
        ServerClass<ServerItemDetector, ServerItemTorch>("cse_alife_item_detector") NOOLITH_ITEM(ServerItemDetector),
        ServerClass<ServerItemArtefact, ServerItem>("cse_alife_item_artefact") NOOLITH_ITEM(ServerItemArtefact),
        ServerClass<ServerItemPda, ServerItem>("cse_alife_item_pda") NOOLITH_ITEM(ServerItemPda),
        ServerClass<ServerItemDocument, ServerItem>("cse_alife_item_document") NOOLITH_ITEM(ServerItemDocument),
        ServerClass<ServerItemGrenade, ServerItem>("cse_alife_item_grenade") NOOLITH_ITEM(ServerItemGrenade),
        ServerClass<ServerItemExplosive, ServerItem>("cse_alife_item_explosive") NOOLITH_ITEM(ServerItemExplosive),
        ServerClass<ServerItemBolt, ServerItem>("cse_alife_item_bolt") NOOLITH_ITEM(ServerItemBolt),
        ServerClass<ServerItemCustomOutfit, ServerItem>("cse_alife_item_custom_outfit") NOOLITH_ITEM(ServerItemCustomOutfit),
        ServerClass<ServerItemHelmet, ServerItem>("cse_alife_item_helmet") NOOLITH_ITEM(ServerItemHelmet),
        ServerClass<ServerItemAmmo, ServerItem>("cse_alife_item_ammo") NOOLITH_ITEM(ServerItemAmmo),
        ServerClass<ServerItemWeapon, ServerItem>("cse_alife_item_weapon")
            NOOLITH_ITEM(ServerItemWeapon)
            .def("clone_addons", &ServerItemWeapon::clone_addons)
            .def("set_ammo_elapsed", &ServerItemWeapon::set_ammo_elapsed)
            .def("get_ammo_elapsed", &ServerItemWeapon::get_ammo_elapsed)
            .def("get_ammo_magsize", &ServerItemWeapon::get_ammo_magsize),
        ServerClass<ServerItemWeaponMagazined, ServerItemWeapon>("cse_alife_item_weapon_magazined") NOOLITH_ITEM(ServerItemWeaponMagazined),
        ServerClass<ServerItemWeaponMagazinedWGL, ServerItemWeaponMagazined>("cse_alife_item_weapon_magazined_w_gl") NOOLITH_ITEM(ServerItemWeaponMagazinedWGL),
        ServerClass<ServerItemWeaponShotgun, ServerItemWeapon>("cse_alife_item_weapon_shotgun") NOOLITH_ITEM(ServerItemWeaponShotgun),
        ServerClass<ServerItemWeaponAutoShotgun, ServerItemWeaponShotgun>("cse_alife_item_weapon_auto_shotgun") NOOLITH_ITEM(ServerItemWeaponAutoShotgun)
    ];
}
} // namespace noolith::script
