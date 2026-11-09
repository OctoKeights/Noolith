// The server entities as the scripts see them (OpenXRay xrServerEntities/*_script.cpp and the
// script wrappers of xrServer_script_macroses.h): net_packet, every cse_* class with the members the
// scripts read, and CALifeSmartTerrainTask. A script class deriving from a server class (se_actor,
// se_smart_terrain, sim_squad_scripted, ...) has its on_spawn, on_register, STATE_Read and the rest
// called through luabind; the *_static forms are the C++ bases' own, for the scripts'
// cse_alife_smart_zone.on_register(self) calls. Members not ported yet come from lua_help.script
// as placeholders (Catalogue.cpp).

#include "Compiler.h"

#include "ALife.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptIni.h"
#include "ScriptMath.h"
#include "ServerEntities.h"

namespace noolith::script
{
namespace
{
// The script wrappers: a script class deriving from a server class has these called.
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
    void STATE_Read(NetPacket& packet, uint16_t size) override { luabind::call_member<void>(this, "STATE_Read", &packet, size); }
    static void STATE_Read_static(Base* self, NetPacket& packet, uint16_t size) { self->Base::STATE_Read(packet, size); }
    void STATE_Write(NetPacket& packet) override { luabind::call_member<void>(this, "STATE_Write", &packet); }
    static void STATE_Write_static(Base* self, NetPacket& packet) { self->Base::STATE_Write(packet); }
    void UPDATE_Read(NetPacket& packet) override { luabind::call_member<void>(this, "UPDATE_Read", &packet); }
    static void UPDATE_Read_static(Base* self, NetPacket& packet) { self->Base::UPDATE_Read(packet); }
    void UPDATE_Write(NetPacket& packet) override { luabind::call_member<void>(this, "UPDATE_Write", &packet); }
    static void UPDATE_Write_static(Base* self, NetPacket& packet) { self->Base::UPDATE_Write(packet); }
};

template <class Base>
class CreatureWrapper : public DynamicWrapper<Base>
{
public:
    explicit CreatureWrapper(const char* section) : DynamicWrapper<Base>(section) {}

    void on_death(ServerAbstract* killer) override { luabind::call_member<void>(this, "on_death", killer); }
    static void on_death_static(Base* self, ServerAbstract* killer) { self->Base::on_death(killer); }
};

// The virtuals of cse_alife_dynamic_object, defined on each class with its own wrapper.
#define NOOLITH_DYNAMIC_OBJECT_DEFS(T, W)                                                                  \
    .def("on_spawn", &T::on_spawn, &W::on_spawn_static)                                                    \
        .def("on_before_register", &T::on_before_register, &W::on_before_register_static)                  \
        .def("on_register", &T::on_register, &W::on_register_static)                                       \
        .def("on_unregister", &T::on_unregister, &W::on_unregister_static)                                 \
        .def("switch_online", &T::switch_online, &W::switch_online_static)                                 \
        .def("switch_offline", &T::switch_offline, &W::switch_offline_static)                              \
        .def("keep_saved_data_anyway", &T::keep_saved_data_anyway, &W::keep_saved_data_anyway_static)     \
        .def("STATE_Read", &T::STATE_Read, &W::STATE_Read_static)                                          \
        .def("STATE_Write", &T::STATE_Write, &W::STATE_Write_static)                                       \
        .def("UPDATE_Read", &T::UPDATE_Read, &W::UPDATE_Read_static)                                       \
        .def("UPDATE_Write", &T::UPDATE_Write, &W::UPDATE_Write_static)
#define NOOLITH_CREATURE_DEFS(T, W) .def("on_death", &T::on_death, &W::on_death_static)

// A script-derivable class with only the dynamic object's virtuals.
template <class T, class Bases>
luabind::class_<T, Bases, luabind::default_holder, DynamicWrapper<T>> DynamicClass(const char* name)
{
    return luabind::class_<T, Bases, luabind::default_holder, DynamicWrapper<T>>(name)
        .def(luabind::constructor<const char*>())
        NOOLITH_DYNAMIC_OBJECT_DEFS(T, DynamicWrapper<T>);
}

// A script-derivable creature class (on_death too).
template <class T, class Bases>
luabind::class_<T, Bases, luabind::default_holder, CreatureWrapper<T>> CreatureClass(const char* name)
{
    return luabind::class_<T, Bases, luabind::default_holder, CreatureWrapper<T>>(name)
        .def(luabind::constructor<const char*>())
        NOOLITH_DYNAMIC_OBJECT_DEFS(T, CreatureWrapper<T>)
        NOOLITH_CREATURE_DEFS(T, CreatureWrapper<T>);
}

const char* AbstractName(const ServerAbstract* self) { return self->nameReplace.c_str(); }
const char* AbstractSection(const ServerAbstract* self) { return self->sectionName.c_str(); }

const char* TraderProfile(const ServerTraderAbstract* self) { return self->characterProfile.c_str(); }
const char* TraderCommunity(const ServerTraderAbstract* self) { return self->community.c_str(); }
int TraderRank(const ServerTraderAbstract* self) { return self->rank; }
int TraderReputation(const ServerTraderAbstract* self) { return self->reputation; }

// cse_alife_monster_abstract's free-function members (alife_monster_abstract_script.cpp).
uint16_t MonsterSmartTerrainId(const ServerMonsterAbstract* self) { return self->smartTerrainId; }
void MonsterClearSmartTerrain(ServerMonsterAbstract* self) { self->clear_smart_terrain(); }
ServerMonsterBrain* MonsterBrain(ServerMonsterAbstract* self) { return self->brain(); }
float MonsterTravelSpeed(const ServerMonsterAbstract* self) { return self->goingSpeed; }
void MonsterSetTravelSpeed(ServerMonsterAbstract* self, float speed) { self->goingSpeed = speed; }
float MonsterLevelTravelSpeed(const ServerMonsterAbstract* self) { return self->currentSpeed; }
void MonsterSetLevelTravelSpeed(ServerMonsterAbstract* self, float speed) { self->currentSpeed = speed; }
void MonsterTaskActivate(ServerMonsterAbstract*) {}
void MonsterTaskDeactivate(ServerMonsterAbstract*) {}
void MonsterForceSetGoodwill(ServerMonsterAbstract*, int, int) {}
bool MonsterHasDetector(const ServerMonsterAbstract*) { return false; }

// squad_members(): an iterator over {id, object} entries (a closure over a table of them, as
// luabind's return_stl_iterator gives one).
struct GroupMember
{
    uint16_t id = 0xFFFF;
    ServerMonsterAbstract* object = nullptr;
};

int GroupSquadMembers(lua_State* L)
{
    const ServerOnlineOfflineGroup* group = luabind::object_cast<ServerOnlineOfflineGroup*>(luabind::object(luabind::from_stack(L, 1)));
    luabind::object list = luabind::newtable(L);
    int n = 0;
    if (group)
        for (const auto& [id, member] : group->members)
        {
            GroupMember entry;
            entry.id = id;
            entry.object = member;
            list[++n] = entry;
        }
    list["n"] = n;
    list["i"] = 0;
    list.push(L);
    lua_pushcclosure(L, +[](lua_State* S) -> int {
        luabind::object self(luabind::from_stack(S, lua_upvalueindex(1)));
        const int i = luabind::object_cast<int>(self["i"]) + 1;
        const int count = luabind::object_cast<int>(self["n"]);
        if (i > count)
        {
            lua_pushnil(S);
            return 1;
        }
        self["i"] = i;
        luabind::object entry = self[i];
        entry.push(S);
        return 1;
    }, 1);
    return 1;
}
} // namespace

void ExportServerEntities(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();
    module(L)
    [
        class_<NetPacket>("net_packet")
            .def(constructor<>())
            .def("r_u8", &NetPacket::r_u8)
            .def("r_u16", &NetPacket::r_u16)
            .def("r_u32", &NetPacket::r_u32)
            .def("r_u64", &NetPacket::r_u64)
            .def("r_s8", &NetPacket::r_s8)
            .def("r_s16", &NetPacket::r_s16)
            .def("r_s32", &NetPacket::r_s32)
            .def("r_s64", &NetPacket::r_s64)
            .def("r_float", &NetPacket::r_float)
            .def("r_bool", &NetPacket::r_bool)
            .def("r_stringZ", +[](NetPacket* self) { return luabind::string(self->r_stringZ().c_str()); })
            .def("r_vec3", &NetPacket::r_vec3)
            .def("r_dir", &NetPacket::r_dir)
            .def("r_sdir", &NetPacket::r_sdir)
            .def("r_angle8", &NetPacket::r_angle8)
            .def("r_angle16", &NetPacket::r_angle16)
            .def("r_float_q8", &NetPacket::r_float_q8)
            .def("r_float_q16", &NetPacket::r_float_q16)
            .def("r_begin", &NetPacket::r_begin)
            .def("r_eof", &NetPacket::r_eof)
            .def("r_tell", &NetPacket::r_tell)
            .def("r_elapsed", &NetPacket::r_elapsed)
            .def("r_seek", &NetPacket::r_seek)
            .def("r_advance", &NetPacket::r_advance)
            .def("w_u8", &NetPacket::w_u8)
            .def("w_u16", &NetPacket::w_u16)
            .def("w_u32", &NetPacket::w_u32)
            .def("w_u64", &NetPacket::w_u64)
            .def("w_s8", &NetPacket::w_s8)
            .def("w_s16", &NetPacket::w_s16)
            .def("w_s32", &NetPacket::w_s32)
            .def("w_s64", &NetPacket::w_s64)
            .def("w_float", &NetPacket::w_float)
            .def("w_bool", &NetPacket::w_bool)
            .def("w_stringZ", &NetPacket::w_stringZ)
            .def("w_vec3", &NetPacket::w_vec3)
            .def("w_dir", &NetPacket::w_dir)
            .def("w_sdir", &NetPacket::w_sdir)
            .def("w_angle8", &NetPacket::w_angle8)
            .def("w_angle16", &NetPacket::w_angle16)
            .def("w_float_q8", &NetPacket::w_float_q8)
            .def("w_float_q16", &NetPacket::w_float_q16)
            .def("w_begin", &NetPacket::w_begin)
            .def("w_tell", &NetPacket::w_tell)
            .def("w_chunk_open8", &NetPacket::w_chunk_open8)
            .def("w_chunk_close8", &NetPacket::w_chunk_close8)
            .def("w_chunk_open16", &NetPacket::w_chunk_open16)
            .def("w_chunk_close16", &NetPacket::w_chunk_close16),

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
            .def("move_offline", (void (ServerALifeObject::*)(bool))(&ServerALifeObject::move_offline))
            .def("spawn_ini", &ServerALifeObject::SpawnIni),

        DynamicClass<ServerDynamicObject, bases<ServerALifeObject>>("cse_alife_dynamic_object"),

        class_<ServerVisual>("cse_visual"),
        class_<ServerPhSkeleton>("cse_ph_skeleton"),
        class_<ServerShape>("cse_shape"),
        class_<ServerSchedulable>("cse_alife_schedulable"),
        class_<ServerMotion>("cse_motion"),
        class_<ServerInventoryItem>("cse_alife_inventory_item"),

        DynamicClass<ServerDynamicObjectVisual, bases<ServerDynamicObject, ServerVisual>>("cse_alife_dynamic_object_visual"),

        DynamicClass<ServerSpaceRestrictor, bases<ServerDynamicObject, ServerShape>>("cse_alife_space_restrictor"),

        DynamicClass<ServerSmartZone, bases<ServerSpaceRestrictor, ServerSchedulable>>("cse_alife_smart_zone")
            .def("update", &ServerSmartZone::update)
            .def("register_npc", &ServerSmartZone::register_npc)
            .def("unregister_npc", &ServerSmartZone::unregister_npc)
            .def("enabled", &ServerSmartZone::enabled)
            .def("suitable", &ServerSmartZone::suitable)
            .def("detect_probability", &ServerSmartZone::detect_probability)
            .def("smart_touch", &ServerSmartZone::smart_touch),

        DynamicClass<ServerLevelChanger, bases<ServerSpaceRestrictor>>("cse_alife_level_changer"),

        DynamicClass<ServerSmartCover, bases<ServerDynamicObject, ServerShape>>("cse_smart_cover")
            .def("description", &ServerSmartCover::description)
            .def("set_available_loopholes", +[](ServerSmartCover* self, object loopholes) { self->availableLoopholes = loopholes; }),

        DynamicClass<ServerCustomZone, bases<ServerSpaceRestrictor>>("cse_custom_zone"),
        DynamicClass<ServerAnomalousZone, bases<ServerCustomZone>>("cse_anomalous_zone"),
        DynamicClass<ServerTorridZone, bases<ServerCustomZone, ServerMotion>>("cse_torrid_zone"),
        DynamicClass<ServerZoneVisual, bases<ServerAnomalousZone, ServerVisual>>("cse_zone_visual"),
        DynamicClass<ServerTeamBaseZone, bases<ServerSpaceRestrictor>>("cse_alife_team_base_zone"),

        DynamicClass<ServerObjectPhysic, bases<ServerDynamicObjectVisual, ServerPhSkeleton>>("cse_alife_object_physic"),
        DynamicClass<ServerObjectHangingLamp, bases<ServerDynamicObjectVisual, ServerPhSkeleton>>("cse_alife_object_hanging_lamp"),
        DynamicClass<ServerObjectBreakable, bases<ServerDynamicObjectVisual>>("cse_alife_object_breakable"),
        DynamicClass<ServerObjectClimable, bases<ServerDynamicObject, ServerShape>>("cse_alife_object_climable"),
        DynamicClass<ServerObjectProjector, bases<ServerDynamicObjectVisual>>("cse_alife_object_projector"),
        DynamicClass<ServerInventoryBox, bases<ServerDynamicObjectVisual>>("cse_alife_inventory_box"),
        DynamicClass<ServerHelicopter, bases<ServerDynamicObjectVisual, ServerMotion, ServerPhSkeleton>>("cse_alife_helicopter"),
        DynamicClass<ServerCar, bases<ServerDynamicObjectVisual, ServerPhSkeleton>>("cse_alife_car"),

        DynamicClass<ServerItem, bases<ServerDynamicObjectVisual, ServerInventoryItem>>("cse_alife_item")
            .def("bfUseful", &ServerItem::bfUseful),
        DynamicClass<ServerItemAmmo, bases<ServerItem>>("cse_alife_item_ammo"),
        DynamicClass<ServerItemWeapon, bases<ServerItem>>("cse_alife_item_weapon")
            .def("clone_addons", +[](ServerItemWeapon* self, ServerItemWeapon* from) { if (from) self->addonFlags = from->addonFlags; }),
        DynamicClass<ServerItemWeaponMagazined, bases<ServerItemWeapon>>("cse_alife_item_weapon_magazined"),
        DynamicClass<ServerItemWeaponMagazinedWGl, bases<ServerItemWeaponMagazined>>("cse_alife_item_weapon_magazined_w_gl"),
        DynamicClass<ServerItemWeaponShotgun, bases<ServerItemWeapon>>("cse_alife_item_weapon_shotgun"),
        DynamicClass<ServerItemWeaponAutoShotgun, bases<ServerItemWeapon>>("cse_alife_item_weapon_auto_shotgun"),
        DynamicClass<ServerItemGrenade, bases<ServerItem>>("cse_alife_item_grenade"),
        DynamicClass<ServerItemExplosive, bases<ServerItem>>("cse_alife_item_explosive"),
        DynamicClass<ServerItemBolt, bases<ServerItem>>("cse_alife_item_bolt"),
        DynamicClass<ServerItemTorch, bases<ServerItem>>("cse_alife_item_torch"),
        DynamicClass<ServerItemDetector, bases<ServerItem>>("cse_alife_item_detector"),
        DynamicClass<ServerItemPda, bases<ServerItem>>("cse_alife_item_pda"),
        DynamicClass<ServerItemDocument, bases<ServerItem>>("cse_alife_item_document"),
        DynamicClass<ServerItemArtefact, bases<ServerItem>>("cse_alife_item_artefact"),
        DynamicClass<ServerItemCustomOutfit, bases<ServerItem>>("cse_alife_item_custom_outfit"),
        DynamicClass<ServerItemHelmet, bases<ServerItem>>("cse_alife_item_helmet"),

        CreatureClass<ServerCreatureAbstract, bases<ServerDynamicObjectVisual>>("cse_alife_creature_abstract")
            .def_readwrite("team", &ServerCreatureAbstract::team)
            .def_readwrite("squad", &ServerCreatureAbstract::squad)
            .def_readwrite("group", &ServerCreatureAbstract::group)
            .def("g_team", &ServerCreatureAbstract::g_team)
            .def("g_squad", &ServerCreatureAbstract::g_squad)
            .def("g_group", &ServerCreatureAbstract::g_group)
            .def("alive", &ServerCreatureAbstract::alive)
            .def("health", &ServerCreatureAbstract::get_health),

        CreatureClass<ServerCreatureCrow, bases<ServerCreatureAbstract>>("cse_alife_creature_crow"),

        class_<ServerMonsterBrain>("CALifeMonsterBrain")
            .def("can_choose_alife_tasks", &ServerMonsterBrain::can_choose_alife_tasks)
            .def("update", &ServerMonsterBrain::update)
            .def("movement", +[](ServerMonsterBrain*) { return object(); }),

        CreatureClass<ServerMonsterAbstract, bases<ServerCreatureAbstract, ServerSchedulable>>("cse_alife_monster_abstract")
            .def_readwrite("group_id", &ServerMonsterAbstract::groupId)
            .def_readwrite("m_smart_terrain_id", &ServerMonsterAbstract::smartTerrainId)
            .def("smart_terrain_id", &MonsterSmartTerrainId)
            .def("clear_smart_terrain", &MonsterClearSmartTerrain)
            .def("brain", &MonsterBrain)
            .def("rank", &ServerMonsterAbstract::rank)
            .def("kill", &ServerMonsterAbstract::kill)
            .def("update", &ServerMonsterAbstract::update)
            .def("travel_speed", &MonsterTravelSpeed)
            .def("travel_speed", &MonsterSetTravelSpeed)
            .def("current_level_travel_speed", &MonsterLevelTravelSpeed)
            .def("current_level_travel_speed", &MonsterSetLevelTravelSpeed)
            .def("smart_terrain_task_activate", &MonsterTaskActivate)
            .def("smart_terrain_task_deactivate", &MonsterTaskDeactivate)
            .def("force_set_goodwill", &MonsterForceSetGoodwill)
            .def("has_detector", &MonsterHasDetector),

        class_<ServerTraderAbstract>("cse_alife_trader_abstract")
            .def("profile_name", &TraderProfile)
            .def("community", &TraderCommunity)
            .def("rank", &TraderRank)
            .def("reputation", &TraderReputation),

        CreatureClass<ServerHumanAbstract, bases<ServerTraderAbstract, ServerMonsterAbstract>>("cse_alife_human_abstract")
            .def("set_rank", &ServerHumanAbstract::set_rank)
            .def("profile_name", &TraderProfile)
            .def("community", &TraderCommunity)
            .def("rank", &TraderRank)
            .def("reputation", &TraderReputation),
        CreatureClass<ServerHumanStalker, bases<ServerHumanAbstract, ServerPhSkeleton>>("cse_alife_human_stalker"),
        CreatureClass<ServerMonsterBase, bases<ServerMonsterAbstract, ServerPhSkeleton>>("cse_alife_monster_base"),
        CreatureClass<ServerPsyDogPhantom, bases<ServerMonsterBase>>("cse_alife_psydog_phantom"),
        CreatureClass<ServerMonsterZombie, bases<ServerMonsterAbstract>>("cse_alife_monster_zombie"),
        CreatureClass<ServerMonsterRat, bases<ServerMonsterAbstract, ServerInventoryItem>>("cse_alife_monster_rat"),
        DynamicClass<ServerTrader, bases<ServerDynamicObjectVisual, ServerTraderAbstract>>("cse_alife_trader"),

        CreatureClass<ServerCreatureActor, bases<ServerCreatureAbstract, ServerTraderAbstract, ServerPhSkeleton>>("cse_alife_creature_actor"),

        class_<GroupMember>("cse_alife_online_offline_group_member")
            .def_readonly("id", &GroupMember::id)
            .property("object", +[](const GroupMember* self) { return self->object; }),

        DynamicClass<ServerOnlineOfflineGroup, bases<ServerDynamicObject, ServerSchedulable>>("cse_alife_online_offline_group")
            .def("register_member", &ServerOnlineOfflineGroup::register_member)
            .def("unregister_member", &ServerOnlineOfflineGroup::unregister_member)
            .def("commander_id", &ServerOnlineOfflineGroup::commander_id)
            .def("npc_count", &ServerOnlineOfflineGroup::npc_count)
            .def("clear_location_types", &ServerOnlineOfflineGroup::clear_location_types)
            .def("add_location_type", &ServerOnlineOfflineGroup::add_location_type)
            .def("force_change_position", &ServerOnlineOfflineGroup::force_change_position)
            .def("update", &ServerOnlineOfflineGroup::update),

        class_<SmartTerrainTask>("CALifeSmartTerrainTask")
            .def(constructor<uint16_t, uint32_t>())
            .def(constructor<const char*>())
            .def(constructor<const char*, uint32_t>())
            .def("game_vertex_id", &SmartTerrainTask::game_vertex_id)
            .def("level_vertex_id", &SmartTerrainTask::level_vertex_id)
            .def("position", &SmartTerrainTask::position)
    ];
    // squad_members() goes on the class by hand (a closure over the members).
    luabind::object groupClass = luabind::globals(L)["cse_alife_online_offline_group"];
    lua_pushcfunction(L, &GroupSquadMembers);
    groupClass["squad_members"] = luabind::object(luabind::from_stack(L, -1));
    lua_pop(L, 1);
}
} // namespace noolith::script
