// Objects of the level as the scripts see them: game_object (CScriptGameObject, the parts ported so
// far) and object_binder (CScriptBinderObject with its wrapper, so script binders such as
// bind_stalker's actor_binder override reinit, net_spawn, update ...), the binding of an object to
// its section's script_binding (CScriptBinder), device() (CRenderDevice) and level basics. The
// classes themselves are in GameObject.h.

#include "Compiler.h"

#include "ALife.h"
#include "GameObject.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Items.h"
#include "NoolithData/Game/PostProcess.h"
#include "NoolithData/Game/Shapes.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"
#include "StalkerPlanner.h"

#include <cmath>
#include <map>
#include <memory>

namespace noolith::script
{
class BinderObjectWrapper : public BinderObject, public luabind::wrap_base
{
public:
    explicit BinderObjectWrapper(GameObject* object) : BinderObject(object) {}

    void reinit() override { luabind::call_member<void>(this, "reinit"); }
    static void reinit_static(BinderObject* self) { self->BinderObject::reinit(); }
    void reload(const char* section) override { luabind::call_member<void>(this, "reload", section); }
    static void reload_static(BinderObject* self, const char* section) { self->BinderObject::reload(section); }
    bool net_Spawn(luabind::object data) override { return luabind::call_member<bool>(this, "net_spawn", data); }
    static bool net_Spawn_static(BinderObject* self, luabind::object data) { return self->BinderObject::net_Spawn(data); }
    void net_Destroy() override { luabind::call_member<void>(this, "net_destroy"); }
    static void net_Destroy_static(BinderObject* self) { self->BinderObject::net_Destroy(); }
    void shedule_Update(uint32_t dt) override { luabind::call_member<void>(this, "update", dt); }
    static void shedule_Update_static(BinderObject* self, uint32_t dt) { self->BinderObject::shedule_Update(dt); }
    bool net_SaveRelevant() override { return luabind::call_member<bool>(this, "net_save_relevant"); }
    static bool net_SaveRelevant_static(BinderObject* self) { return self->BinderObject::net_SaveRelevant(); }
    void net_Relcase(GameObject* object) override { luabind::call_member<void>(this, "net_Relcase", object); }
    static void net_Relcase_static(BinderObject* self, GameObject* object) { self->BinderObject::net_Relcase(object); }
};

GameObject::~GameObject()
{
    ClearBinder();
    StopSounds(); // what it says goes with it
}

void GameObject::StopSounds()
{
    for (const PlayingSound& sound : playingSounds)
        GetEngine().GetHost().StopSound(sound.handle, false);
    playingSounds.clear();
}

bool GameObject::alive() const
{
    if (dead)
        return false;
    const ALifeSimulator* alife = engine.ALife();
    const ServerCreatureAbstract* creature = alife && desc.id != 0 ? dynamic_cast<const ServerCreatureAbstract*>(alife->Object(desc.id)) : nullptr;
    return !creature || creature->health > 0.0f;
}

uint32_t GameObject::level_vertex_id() const
{
    const ai::LevelGraph* graph = engine.LevelName().empty() ? nullptr : engine.Graphs().Level(engine.LevelName());
    return graph ? graph->VertexNear(desc.position) : ai::kInvalidVertex;
}

uint16_t GameObject::game_vertex_id() const
{
    return engine.LevelName().empty() ? ai::kInvalidGameVertex : engine.Graphs().GameVertexAt(engine.LevelName(), desc.position);
}

void GameObjectDeleter::operator()(GameObject* object) const { delete object; }

void GameObject::bind_object(BinderObject* inBinder) { binder.reset(inBinder); }

void GameObject::ClearBinder()
{
    binder.reset();
    callbacks.clear();
}

void GameObject::SetCallback(int type, luabind::object function, luabind::object self)
{
    if (!function.is_valid() || luabind::type(function) != LUA_TFUNCTION)
    {
        callbacks.erase(type);
        return;
    }
    if (self.is_valid() && luabind::type(self) == LUA_TNIL)
        self = luabind::object();
    callbacks[type] = ScriptCallback{function, self};
}

namespace
{
// device(): CRenderDevice as the scripts read it.
struct RenderDevice
{
    Engine* engine = nullptr;
    FrameInfo Info() const { return engine ? engine->GetHost().Frame() : FrameInfo(); }
    static uint32_t frame(const RenderDevice* d) { return d->Info().frame; }
    static uint32_t time_delta(const RenderDevice* d) { return d->Info().deltaMs; }
    static float f_time_delta(const RenderDevice* d) { return d->Info().deltaSeconds; }
    static uint32_t precache_frame(const RenderDevice*) { return 0; }
    static uint32_t width(const RenderDevice* d) { return d->Info().width; }
    static uint32_t height(const RenderDevice* d) { return d->Info().height; }
    static float fov(const RenderDevice* d) { return d->Info().fov; }
    // fASPECT: height over width (CCameraManager::Update)
    static float aspect_ratio(const RenderDevice* d)
    {
        const FrameInfo info = d->Info();
        return info.width ? float(info.height) / float(info.width) : 1.0f;
    }
    static Fvector V(const float v[3]) { return Fvector().set(v[0], v[1], v[2]); }
    static Fvector cam_pos(const RenderDevice* d) { return V(d->Info().cameraPosition); }
    static Fvector cam_dir(const RenderDevice* d) { return V(d->Info().cameraDirection); }
    static Fvector cam_top(const RenderDevice* d) { return V(d->Info().cameraTop); }
    static Fvector cam_right(const RenderDevice* d) { return V(d->Info().cameraRight); }
    static bool is_paused(const RenderDevice*) { return false; }
    static uint32_t time_global(const RenderDevice* d) { return d->engine ? d->engine->GetHost().TimeGlobal() : 0; }
};

uint64_t GameTimeMs(lua_State* L)
{
    Engine* e = Engine::Get(L);
    return e ? e->GetHost().GameTime() : 0;
}
} // namespace

namespace
{
// CInventoryOwner's info portions, kept by the simulator as X-Ray's KNOWN_INFO registry.
bool GiveInfo(GameObject* self, const char* info) { return TransferInfoPortion(self->GetEngine(), self->id(), info, true); }
bool DisableInfo(GameObject* self, const char* info) { return TransferInfoPortion(self->GetEngine(), self->id(), info, false); }
bool ObjectHasInfo(GameObject* self, const char* info)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife && alife->HasInfo(self->id(), info);
}
bool ObjectDontHasInfo(GameObject* self, const char* info) { return !ObjectHasInfo(self, info); }

// CScriptGameObject::inside: a space restrictor's shapes hold the point (a sphere of radius
// epsilon about it), as CSpaceRestrictor::inside tests it.
bool ObjectInsideEps(const GameObject* self, const Fvector& point, float epsilon)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerDynamicObject* object = alife ? alife->Object(self->id()) : nullptr;
    const ServerShape* shape = dynamic_cast<const ServerShape*>(object);
    if (!shape)
    {
        self->GetEngine().Log(LogLevel::Error, std::string("inside: ") + self->name() + " is not a space restrictor");
        return false;
    }
    game::RestrictorShapes shapes;
    const float position[3] = {object->position.x, object->position.y, object->position.z};
    const float angles[3] = {object->angle.x, object->angle.y, object->angle.z};
    shapes.SetTransform(position, angles);
    for (const ServerShape::Shape& s : shape->shapes)
    {
        if (s.type == 0)
            shapes.AddSphere(s.sphere, s.sphere[3]);
        else
            shapes.AddBox(s.box);
    }
    const float p[3] = {point.x, point.y, point.z};
    return shapes.Inside(p, epsilon);
}
bool ObjectInside(const GameObject* self, const Fvector& point) { return ObjectInsideEps(self, point, 0.001f); }

// CGameObject::Center: the middle of the object's model. The models aren't known here, so a
// person's (and the actor's) is taken as 0.9 above their feet and a monster's as 0.5; anything
// else is at its position.
Fvector ObjectCenter(const GameObject* self)
{
    Fvector center = self->position();
    ALifeSimulator* alife = self->GetEngine().ALife();
    const ServerDynamicObject* object = alife ? alife->Object(self->id()) : nullptr;
    if (dynamic_cast<const ServerTraderAbstract*>(object))
        center.y += 0.9f;
    else if (dynamic_cast<const ServerMonsterAbstract*>(object))
        center.y += 0.5f;
    return center;
}

// set_callback's three forms: (type) takes the callback off, (type, function[, object]) sets it.
void SetCallbackOff(GameObject* self, int type) { self->SetCallback(type, luabind::object(), luabind::object()); }
void SetCallbackFn(GameObject* self, int type, luabind::object function) { self->SetCallback(type, function, luabind::object()); }
void SetCallbackMethod(GameObject* self, int type, luabind::object function, luabind::object object)
{
    self->SetCallback(type, function, object);
}

// level.add_pp_effector / remove_pp_effector / set_pp_effector_factor: the post-process effectors
// the scripts have on, by their ids (CActorCameraManager's pp effectors).
struct PostEffectorStore
{
    game::PostProcessEffectors playing;
    std::map<std::string, std::shared_ptr<const game::PostProcessAnimation>> files; // by lower-case name; nullptr: not there
    float time = 0.0f;
    bool nightVision = false;
};
constexpr int kNightVisionEffector = 55; // effNightvision
PostEffectorStore& Effectors(Engine* e)
{
    std::shared_ptr<void>& kept = e->Singleton("pp_effectors");
    if (!kept)
        kept = std::make_shared<PostEffectorStore>();
    return *static_cast<PostEffectorStore*>(kept.get());
}

// level.map_add_object_spot and the rest (level_script.cpp over CMapManager).
void AddMapSpot(lua_State* state, uint16_t id, const char* type, const char* hint, bool serializable)
{
    Engine* e = Engine::Get(state);
    if (!e || !type)
        return;
    Engine::MapSpot& spot = e->MapSpots()[id][type];
    ++spot.count;
    spot.hint = hint ? hint : "";
    spot.serializable = spot.serializable || serializable;
}
void MapAddObjectSpot(lua_State* state, uint16_t id, const char* type, const char* hint) { AddMapSpot(state, id, type, hint, false); }
void MapAddObjectSpotSer(lua_State* state, uint16_t id, const char* type, const char* hint) { AddMapSpot(state, id, type, hint, true); }
void MapRemoveObjectSpot(lua_State* state, uint16_t id, const char* type)
{
    Engine* e = Engine::Get(state);
    if (!e || !type)
        return;
    auto object = e->MapSpots().find(id);
    if (object == e->MapSpots().end())
        return;
    auto spot = object->second.find(type);
    if (spot == object->second.end())
        return;
    if (--spot->second.count == 0)
        object->second.erase(spot);
    if (object->second.empty())
        e->MapSpots().erase(object);
}
uint16_t MapHasObjectSpot(lua_State* state, uint16_t id, const char* type)
{
    Engine* e = Engine::Get(state);
    if (!e || !type)
        return 0;
    auto object = e->MapSpots().find(id);
    if (object == e->MapSpots().end())
        return 0;
    auto spot = object->second.find(type);
    return spot == object->second.end() ? 0 : spot->second.count;
}
void MapChangeSpotHint(lua_State* state, uint16_t id, const char* type, const char* hint)
{
    Engine* e = Engine::Get(state);
    if (!e || !type)
        return;
    auto object = e->MapSpots().find(id);
    if (object == e->MapSpots().end())
        return;
    auto spot = object->second.find(type);
    if (spot != object->second.end())
        spot->second.hint = hint ? hint : "";
}
} // namespace

void ExportObjects(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    lua_State* L = engine.State();
    // game_object: the functions here, then a person's and a monster's (ScriptPeople.cpp).
    class_<GameObject> gameObject("game_object");
    gameObject
        .def("id", &GameObject::id)
        .def("name", &GameObject::name)
        .def("section", &GameObject::section)
        .def("story_id", &GameObject::story_id)
        .def("clsid", &GameObject::clsid)
        .def("alive", &GameObject::alive)
        .def("position", &GameObject::position)
        .def("direction", &GameObject::direction)
        .def("level_vertex_id", &GameObject::level_vertex_id)
        .def("game_vertex_id", &GameObject::game_vertex_id)
        .def("bind_object", &GameObject::bind_object, adopt<2>())
        .def("set_callback", &SetCallbackOff)
        .def("set_callback", &SetCallbackFn)
        .def("set_callback", &SetCallbackMethod)
        .def("give_info_portion", &GiveInfo)
        .def("disable_info_portion", &DisableInfo)
        .def("has_info", &ObjectHasInfo)
        .def("dont_has_info", &ObjectDontHasInfo)
        .def("center", &ObjectCenter)
        .def("hide_weapon", +[](GameObject* self) { self->GetEngine().BlockWeapon(true); })
        .def("restore_weapon", +[](GameObject* self) { self->GetEngine().BlockWeapon(false); })
        .def("inside", &ObjectInside)
        .def("inside", &ObjectInsideEps);
    ExportPeople(engine, gameObject);
    ExportDialogs(engine, gameObject);
    ExportTasks(engine, gameObject);
    ExportNews(gameObject);
    ExportInventory(gameObject);
    ExportTrade(gameObject);

    module(L)
    [
        gameObject,

        class_<BinderObject, no_bases, default_holder, BinderObjectWrapper>("object_binder")
            .def_readwrite("object", &BinderObject::m_object)
            .def(constructor<GameObject*>())
            .def("reinit", &BinderObject::reinit, &BinderObjectWrapper::reinit_static)
            .def("reload", &BinderObject::reload, &BinderObjectWrapper::reload_static)
            .def("net_spawn", &BinderObject::net_Spawn, &BinderObjectWrapper::net_Spawn_static)
            .def("net_destroy", &BinderObject::net_Destroy, &BinderObjectWrapper::net_Destroy_static)
            .def("update", &BinderObject::shedule_Update, &BinderObjectWrapper::shedule_Update_static)
            .def("net_save_relevant", &BinderObject::net_SaveRelevant, &BinderObjectWrapper::net_SaveRelevant_static)
            .def("net_Relcase", &BinderObject::net_Relcase, &BinderObjectWrapper::net_Relcase_static),

        class_<RenderDevice>("render_device")
            .property("frame", &RenderDevice::frame)
            .property("time_delta", &RenderDevice::time_delta)
            .property("f_time_delta", &RenderDevice::f_time_delta)
            .property("precache_frame", &RenderDevice::precache_frame)
            .property("width", &RenderDevice::width)
            .property("height", &RenderDevice::height)
            .property("fov", &RenderDevice::fov)
            .property("aspect_ratio", &RenderDevice::aspect_ratio)
            .property("cam_pos", &RenderDevice::cam_pos)
            .property("cam_dir", &RenderDevice::cam_dir)
            .property("cam_top", &RenderDevice::cam_top)
            .property("cam_right", &RenderDevice::cam_right)
            .def("is_paused", &RenderDevice::is_paused)
            .def("pause", +[](RenderDevice*, bool) {}) // the game pauses itself around the menu
            .def("time_global", &RenderDevice::time_global),

        def("device", +[](lua_State* state) -> RenderDevice* {
            Engine* e = Engine::Get(state);
            std::shared_ptr<void>& kept = e->Singleton("device");
            if (!kept)
            {
                auto d = std::make_shared<RenderDevice>();
                d->engine = e;
                kept = d;
            }
            return static_cast<RenderDevice*>(kept.get());
        })
    ];

    module(L, "level")
    [
        def("name", +[](lua_State* state) -> const char* {
            Engine* e = Engine::Get(state);
            return e ? e->LevelName().c_str() : "";
        }),
        def("present", +[](lua_State* state) -> bool {
            Engine* e = Engine::Get(state);
            return e && !e->LevelName().empty();
        }),
        def("object_by_id", +[](lua_State* state, uint16_t id) -> GameObject* {
            Engine* e = Engine::Get(state);
            return e ? e->FindObject(id) : nullptr;
        }),
        def("get_time_days", +[](lua_State* state) -> uint32_t {
            // the day of the month (level_script.cpp: split_time)
            uint32_t year, month, day, hours, minutes, seconds, ms;
            XraySplitTime(GameTimeMs(state), year, month, day, hours, minutes, seconds, ms);
            return day;
        }),
        // The map's object spots (CMapManager: AddMapLocation adds a reference to a spot already
        // there, RemoveMapLocation takes one away, HasMapLocation is the count).
        def("map_add_object_spot", &MapAddObjectSpot),
        def("map_add_object_spot_ser", &MapAddObjectSpotSer),
        def("map_remove_object_spot", &MapRemoveObjectSpot),
        def("map_has_object_spot", &MapHasObjectSpot),
        def("map_change_spot_hint", &MapChangeSpotHint),
        def("get_time_hours", +[](lua_State* state) -> uint32_t { return static_cast<uint32_t>((GameTimeMs(state) / 3600000ull) % 24); }),
        def("get_time_minutes", +[](lua_State* state) -> uint32_t { return static_cast<uint32_t>((GameTimeMs(state) / 60000ull) % 60); }),
        def("get_game_difficulty", +[](lua_State* state) -> int {
            Engine* e = Engine::Get(state);
            return e ? e->GameDifficulty() : 1;
        }),
        // The HUD's indicators (CUIGameCustom::ShowGameIndicators / HideGameIndicators).
        def("show_indicators", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->SetHudVisible(true);
        }),
        def("hide_indicators", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->SetHudVisible(false);
        }),
        def("show_weapon", +[](lua_State* state, bool shown) {
            if (Engine* e = Engine::Get(state))
                e->SetWeaponShown(shown);
        }),
        def("hide_indicators_safe", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->SetHudVisible(false);
        }),
        // The player's controls (level_script's enable_input / disable_input: g_bDisableAllInput).
        def("enable_input", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->GetHost().SetInputEnabled(true);
        }),
        def("disable_input", +[](lua_State* state) {
            if (Engine* e = Engine::Get(state))
                e->GetHost().SetInputEnabled(false);
        }),
        // The weather (CEnvironment::SetWeather: by name, at once when forced, else blended on).
        def("set_weather", +[](lua_State* state, const char* name, bool forced) {
            Engine* e = Engine::Get(state);
            if (e && !e->GetHost().SetWeather(name ? name : "", forced))
                e->Log(LogLevel::Warning, std::string("level.set_weather: no weather ") + (name ? name : "") + " in this game");
        }),
        def("get_weather", +[](lua_State* state) -> luabind::string {
            Engine* e = Engine::Get(state);
            return e ? e->GetHost().WeatherName().c_str() : "";
        }),
        // Weather effects (level.start_weather_fx, the blowout's sky) aren't ported: none plays.
        def("is_wfx_playing", +[]() -> bool { return false; }),
        def("add_pp_effector", +[](lua_State* state, const char* file, int id, bool loop) {
            Engine* e = Engine::Get(state);
            if (!e || !file)
                return;
            e->AddPostEffector(id, file, loop);
            e->GetHost().PostProcessEffector(id, file, loop);
        }),
        def("remove_pp_effector", +[](lua_State* state, int id) {
            // CPostprocessAnimator::Stop(1): it fades out over a second.
            Engine* e = Engine::Get(state);
            if (e && e->PostEffectors().Stop(id, 1.0f))
                e->GetHost().PostProcessEffector(id, std::string(), false);
        }),
        def("set_pp_effector_factor", +[](lua_State* state, int id, float factor, float speed) {
            if (Engine* e = Engine::Get(state))
                e->PostEffectors().SetDesiredFactor(id, factor, speed);
        }),
        def("set_pp_effector_factor", +[](lua_State* state, int id, float factor) {
            if (Engine* e = Engine::Get(state))
                e->PostEffectors().SetCurrentFactor(id, factor);
        })
    ];
}

game::PostProcessEffectors& Engine::PostEffectors() { return Effectors(this).playing; }

bool Engine::AddPostEffector(int id, const std::string& file, bool cyclic)
{
    // level.add_pp_effector: $game_anims$\<file> (the level's folder first in X-Ray; none of the games has one there).
    PostEffectorStore& effectors = Effectors(this);
    std::string key = file;
    for (char& c : key)
        c = c == '\\' ? '/' : static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    auto kept = effectors.files.find(key);
    if (kept == effectors.files.end())
    {
        std::shared_ptr<game::PostProcessAnimation> animation;
        std::string bytes;
        if (host.ReadFile(dataDir + "/anims/" + key, bytes))
        {
            animation = std::make_shared<game::PostProcessAnimation>();
            if (!animation->Load(reinterpret_cast<const std::uint8_t*>(bytes.data()), bytes.size()))
                animation.reset();
        }
        if (!animation)
            host.Log(LogLevel::Warning, "The post-process effector " + file + " can't be read");
        kept = effectors.files.emplace(key, std::move(animation)).first;
    }
    if (!kept->second)
        return false;
    effectors.playing.Add(id, kept->second, cyclic);
    return true;
}

const game::PostProcessInfo& Engine::UpdatePostEffectors(float deltaSeconds)
{
    PostEffectorStore& effectors = Effectors(this);
    effectors.time += deltaSeconds;
    return effectors.playing.Update(effectors.time, deltaSeconds);
}

bool Engine::NightVisionOn() { return Effectors(this).nightVision; }

bool Engine::SwitchNightVision()
{
    // CTorch::SwitchNightVision: the worn helmet's night vision, else the outfit's
    // (nightvision_sect, whose pp_eff_name is the effector); without one the key does nothing.
    PostEffectorStore& effectors = Effectors(this);
    if (effectors.nightVision)
    {
        effectors.nightVision = false;
        effectors.playing.Stop(kNightVisionEffector, 100000.0f); // RemoveEffector: off at once
        return true;
    }
    game::Actor* actor = GameActor();
    const game::ItemCatalogue* catalogue = actor ? actor->inventory.Catalogue() : nullptr;
    const Ini* ini = catalogue ? catalogue->GetIni() : nullptr;
    if (!ini || actor->condition.IsDead())
        return false;
    std::string section;
    for (const game::Item* item : actor->inventory.All())
        if (item->place == game::Place::Slot && item->info && (item->info->kind == game::ItemKind::Helmet || item->info->kind == game::ItemKind::Outfit))
            if (const std::string* vision = ini->ReadString(item->section, "nightvision_sect"); vision && !vision->empty())
                if (section.empty() || item->info->kind == game::ItemKind::Helmet)
                    section = *vision;
    const std::string* file = section.empty() ? nullptr : ini->ReadString(section, "pp_eff_name");
    if (!file || !AddPostEffector(kNightVisionEffector, *file, true))
        return false;
    effectors.nightVision = true;
    return true;
}

GameObject* Engine::SpawnObject(const ObjectSpawn& spawn)
{
    // An id that's taken stops X-Ray; here the object that has it stays and this one doesn't come in.
    if (const GameObject* existing = FindObject(spawn.id))
    {
        host.Log(LogLevel::Error, "Object " + spawn.name + " can't come in: its id " + std::to_string(spawn.id) + " is " + existing->desc.name + "'s");
        return nullptr;
    }
    GameObject* raw = new GameObject(*this, spawn);
    objects[spawn.id] = std::unique_ptr<GameObject, GameObjectDeleter>(raw);
    // CGameObject::net_Spawn: shedule_register (the actor's frame is its host's, every frame).
    if (spawn.id != 0)
        levelScheduler.Register(spawn.id, host.TimeGlobal());

    PreparePerson(*raw);

    // CAI_Stalker::reload: a person's brain is set up first, its binder's reinit adds to it.
    if (IsStalkerSection(*this, spawn.section))
    {
        auto planner = std::make_unique<StalkerPlanner>(*this);
        planner->setup(raw);
        raw->SetMotivationPlanner(std::move(planner));
    }

    // CScriptBinder::reload: the section's script_binding function, called with the object.
    Ini* ini = SystemIni();
    const std::string* binding = ini ? ini->ReadString(spawn.section, "script_binding") : nullptr;
    if (!binding)
        return raw;
    const int top = lua_gettop(L);
    int index = 0;
    std::string error;
    if (!FunctionObject(*binding, LUA_TFUNCTION, index))
    {
        host.Log(LogLevel::Error, "Cannot find the script binding " + *binding + " of " + spawn.name);
        lua_settop(L, top);
        return raw;
    }
    luabind::object(L, raw).push(L);
    if (!Call(1, 0, error))
    {
        host.Log(LogLevel::Error, error);
        lua_settop(L, top);
        return raw;
    }
    lua_settop(L, top);

    // Then reload(section), reinit(), net_spawn() as CGameObject::net_Spawn calls them.
    BinderObject* binder = raw->Binder();
    if (!binder)
        return raw;
    bool spawned = true;
    try
    {
        binder->reload(spawn.section.c_str());
        binder->reinit();
        // net_spawn gets the object's server object (the actor's se_actor), as from the simulator.
        const luabind::object serverObject = alife ? alife->ScriptObject(spawn.id) : luabind::object();
        spawned = binder->net_Spawn(serverObject);
    }
    catch (const std::exception& e)
    {
        host.Log(LogLevel::Error, std::string("The script of ") + spawn.name + ": " + e.what());
        raw->binderFailed = true;
    }
    if (!spawned)
    {
        // CLevel::g_sv_Spawn: an object that refuses to spawn is destroyed (its net_destroy first).
        host.Log(LogLevel::Warning, "The script of " + spawn.name + " refused to spawn it.");
        DestroyObject(raw);
        return nullptr;
    }
    return raw;
}

void Engine::UpdateObject(GameObject* object, uint32_t deltaMs, const float position[3], const float direction[3])
{
    if (!object)
        return;
    for (int i = 0; i < 3; ++i)
    {
        object->desc.position[i] = position[i];
        object->desc.direction[i] = direction[i];
    }
    if (alife)
        if (ServerDynamicObject* serverObject = alife->Object(object->desc.id))
            serverObject->position.set(position[0], position[1], position[2]);
    BinderObject* binder = object->Binder();
    if (!binder || object->binderFailed)
        return;
    try
    {
        binder->shedule_Update(deltaMs);
    }
    catch (const std::exception& e)
    {
        // luabind::error carries the Lua message (with its traceback, from the pcall callback).
        host.Log(LogLevel::Error, std::string("The script of ") + object->desc.name + " stopped: " + e.what());
        object->binderFailed = true; // X-Ray would stop here; the level goes on without it
    }
}

void Engine::DestroyObject(GameObject* object)
{
    if (!object)
        return;
    if (BinderObject* binder = object->Binder())
    {
        // Even after an error stopped the script: net_destroy is where the scripts let go of the
        // object (db.actor, db.storage), which is about to be gone.
        try
        {
            binder->net_Destroy();
        }
        catch (const std::exception& e)
        {
            // A script stopped already may well fail here too; its first error is in the log.
            host.Log(object->binderFailed ? LogLevel::Detail : LogLevel::Error, std::string("The script of ") + object->desc.name + ": " + e.what());
        }
    }
    levelScheduler.Unregister(object->desc.id); // CGameObject::net_Destroy: shedule_unregister
    objects.erase(object->desc.id);
}

void Engine::DestroyAllObjects()
{
    // The actor last (id 0): the people's net_destroy still finds it (db.actor).
    while (!objects.empty())
        DestroyObject(std::prev(objects.end())->second.get());
}

bool Engine::ObjectRunning(const GameObject* object) const
{
    return object && object->Binder() && !object->binderFailed;
}

GameObject* Engine::FindObject(uint16_t id) const
{
    auto it = objects.find(id);
    return it == objects.end() ? nullptr : it->second.get();
}
int ScriptCallbackId(lua_State* L, const char* name)
{
    luabind::object table = luabind::globals(L)["callback"];
    if (!table.is_valid() || (luabind::type(table) != LUA_TTABLE && luabind::type(table) != LUA_TUSERDATA))
        return -1;
    luabind::object value = table[name];
    return value.is_valid() && luabind::type(value) == LUA_TNUMBER ? luabind::object_cast<int>(value) : -1;
}

void Engine::UpdateLevelObjects(uint32_t deltaMs)
{
    // X-Ray's client objects for the people and monsters the simulator switched online (CAI_Stalker
    // and the monsters, from their server objects), bound to their scripts as any object coming into
    // the level, and gone again as they switch offline. Made after the simulator's frame, so what
    // their scripts do (net_spawn, net_destroy) doesn't change it while it switches.
    std::vector<std::pair<uint16_t, bool>> pending;
    pending.swap(pendingLevelObjects);
    for (const auto& [id, online] : pending)
    {
        GameObject* existing = FindObject(id);
        const ServerDynamicObject* object = alife->Object(id);
        if (online && !existing && object && object->online)
        {
            ObjectSpawn spawn;
            spawn.id = id;
            spawn.name = object->nameReplace;
            spawn.section = object->sectionName;
            spawn.clsid = object->clsid();
            spawn.position[0] = object->position.x;
            spawn.position[1] = object->position.y;
            spawn.position[2] = object->position.z;
            if (const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(object))
            {
                // X-Ray's heading: the direction (-sin h, 0, cos h) is where it faces.
                spawn.direction[0] = -std::sin(creature->torso.x);
                spawn.direction[1] = 0.0f;
                spawn.direction[2] = std::cos(creature->torso.x);
            }
            SpawnObject(spawn);
        }
        else if (!online && existing)
        {
            DestroyItemObjectsOf(id);
            DestroyObject(existing);
        }
    }

    // Every frame (UpdateCL): they are where the simulator walked them.
    (void)deltaMs; // their scripts get the time since their own last update (the scheduler's)
    for (const auto& [id, object] : objects)
    {
        const ServerDynamicObject* serverObject = id != 0 ? alife->Object(id) : nullptr; // the actor's frame is its host's
        if (!serverObject)
            continue;
        object->desc.position[0] = serverObject->position.x;
        object->desc.position[1] = serverObject->position.y;
        object->desc.position[2] = serverObject->position.z;
        if (const ServerCreatureAbstract* creature = dynamic_cast<const ServerCreatureAbstract*>(serverObject))
        {
            object->desc.direction[0] = -std::sin(creature->torso.x);
            object->desc.direction[1] = 0.0f;
            object->desc.direction[2] = std::cos(creature->torso.x);
        }
    }

    // Their scripts and thinking, as X-Ray's object scheduler runs them (CSheduler::Update): not
    // every frame but every 100 ms for a person or monster at the camera to every 625 ms from
    // 200 m away, the longest overdue first, for as long as the frame's time allows.
    const FrameInfo frame = host.Frame();
    const Fvector camera = Fvector().set(frame.cameraPosition[0], frame.cameraPosition[1], frame.cameraPosition[2]);
    levelScheduler.Update(
        host.TimeGlobal(),
        [this, &camera](std::uint32_t id, ObjectScheduler::Scheduled& scheduled) {
            const GameObject* object = FindObject(static_cast<uint16_t>(id));
            if (!object)
                return false; // CGameObject::shedule_Needed
            // CCustomMonster::net_Spawn: shedule.t_min = 100, t_max = 250 (anything else keeps ScheduledBase's).
            if (dynamic_cast<const ServerCreatureAbstract*>(alife->Object(object->desc.id)))
            {
                scheduled.tMin = 100;
                scheduled.tMax = 250;
            }
            // CGameObject::shedule_Scale: the distance to the camera over 200 m; CAI_Stalker's: 0
            // while its scripts ask for the sniper's update rate.
            scheduled.scale = object->sniperUpdateRate ? 0.0f : object->position().distance_to(camera) / 200.0f;
            return true;
        },
        [this](std::uint32_t id, std::uint32_t dt) { ScheduledUpdate(static_cast<uint16_t>(id), dt); });
}

void Engine::ScheduledUpdate(uint16_t id, uint32_t dt)
{
    GameObject* object = FindObject(id);
    if (!object || !alife || !alife->Object(id))
        return;
    if (BinderObject* binder = object->Binder(); binder && !object->binderFailed)
    {
        try
        {
            binder->shedule_Update(dt);
        }
        catch (const std::exception& e)
        {
            // luabind::error carries the Lua message (with its traceback, from the pcall callback).
            host.Log(LogLevel::Error, std::string("The script of ") + object->desc.name + " stopped: " + e.what());
            object->binderFailed = true; // X-Ray would stop here; the level goes on without it
        }
    }
    // (Its own update may have taken it off the level.)
    ScriptActionPlanner* planner = FindObject(id) == object ? object->MotivationPlanner() : nullptr;
    if (!planner || object->plannerFailed || !ObjectRunning(object))
        return;
    try
    {
        planner->update();
    }
    catch (const std::exception& e)
    {
        host.Log(LogLevel::Error, std::string("The logic of ") + object->desc.name + " stopped: " + e.what());
        object->plannerFailed = true; // X-Ray would stop here; the level goes on without it
    }
}

void Engine::LevelObjectDied(uint16_t id, uint16_t killer)
{
    // CEntity::Die: the object's death callback (callback.death) with its killer, before the server
    // hears of it; from then on it's dead to the scripts.
    GameObject* object = FindObject(id);
    if (!object || object->dead)
        return;
    object->dead = true;
    const int death = ScriptCallbackId(L, "death");
    if (death < 0 || !object->HasCallback(death))
        return;
    GameObject* who = killer == 0xFFFF ? nullptr : FindObject(killer);
    object->Callback(death, object, who);
}
} // namespace noolith::script
