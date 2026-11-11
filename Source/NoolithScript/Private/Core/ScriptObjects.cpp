// Objects of the level as the scripts see them: game_object (CScriptGameObject, the parts ported so
// far) and object_binder (CScriptBinderObject with its wrapper, so script binders such as
// bind_stalker's actor_binder override reinit, net_spawn, update ...), the binding of an object to
// its section's script_binding (CScriptBinder), device() (CRenderDevice) and level basics.

#include "Compiler.h"

#include "ALife.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Ini.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include <cmath>
#include <map>

namespace noolith::script
{
class BinderObject;

// game_object
class GameObject
{
public:
    GameObject(Engine& inEngine, const ObjectSpawn& spawn) : desc(spawn), engine(inEngine) {}
    ~GameObject();

    uint16_t id() const { return desc.id; }
    const char* name() const { return desc.name.c_str(); }
    const char* section() const { return desc.section.c_str(); }
    uint32_t story_id() const { return 0xFFFFFFFFu; }
    int clsid() const { return desc.clsid; }
    bool alive() const { return true; }
    Fvector position() const { return Fvector().set(desc.position[0], desc.position[1], desc.position[2]); }
    Fvector direction() const { return Fvector().set(desc.direction[0], desc.direction[1], desc.direction[2]); }
    // The AI graphs' vertices under the object (from its position on the current level).
    uint32_t level_vertex_id() const;
    uint16_t game_vertex_id() const;

    // bind_object (adopt): the binder made by the section's script_binding. The scripts make it through
    // luabind (luabind_new, the C runtime's realloc), so it must go back the same way, not through
    // Unreal's operator delete: luabind::unique_ptr frees it as luabind does.
    void bind_object(BinderObject* binder);
    BinderObject* Binder() const { return binder.get(); }
    void ClearBinder();
    Engine& GetEngine() const { return engine; }

    // set_callback (CScriptGameObject::SetCallback): the script function for one of callback's
    // events (callback.on_item_take ...), with the object it's called on when given; a nil function
    // takes it off. The engine fires them with Callback() as the events come (none do yet: the
    // level's items, trading and the tasks aren't ported).
    void SetCallback(int type, luabind::object function, luabind::object self);
    bool HasCallback(int type) const { return callbacks.count(type) != 0; }
    template <class... Args>
    void Callback(int type, Args&&... args) const;

    ObjectSpawn desc;
    bool binderFailed = false;

private:
    struct ScriptCallback
    {
        luabind::object function;
        luabind::object self;
    };
    Engine& engine;
    luabind::unique_ptr<BinderObject> binder;
    std::map<int, ScriptCallback> callbacks;
};

// object_binder
class BinderObject
{
public:
    explicit BinderObject(GameObject* object) : m_object(object) {}
    virtual ~BinderObject() = default;

    virtual void reinit() {}
    virtual void reload(const char*) {}
    virtual bool net_Spawn(luabind::object) { return true; }
    virtual void net_Destroy() {}
    virtual void shedule_Update(uint32_t) {}
    virtual bool net_SaveRelevant() { return false; }
    virtual void net_Relcase(GameObject*) {}

    GameObject* m_object = nullptr;
};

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

GameObject::~GameObject() { ClearBinder(); }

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

template <class... Args>
void GameObject::Callback(int type, Args&&... args) const
{
    auto it = callbacks.find(type);
    if (it == callbacks.end())
        return;
    try
    {
        if (it->second.self.is_valid())
            it->second.function(it->second.self, std::forward<Args>(args)...);
        else
            it->second.function(std::forward<Args>(args)...);
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The callback " + std::to_string(type) + " of " + desc.name + ": " + e.what());
    }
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
bool GiveInfo(GameObject* self, const char* info)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    if (!alife || !info || alife->HasInfo(self->id(), info))
        return false;
    alife->GiveInfo(self->id(), info);
    return true;
}
bool DisableInfo(GameObject* self, const char* info)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    if (!alife || !info || !alife->HasInfo(self->id(), info))
        return false;
    alife->DisableInfo(self->id(), info);
    return true;
}
bool ObjectHasInfo(GameObject* self, const char* info)
{
    ALifeSimulator* alife = self->GetEngine().ALife();
    return alife && alife->HasInfo(self->id(), info);
}
bool ObjectDontHasInfo(GameObject* self, const char* info) { return !ObjectHasInfo(self, info); }

// set_callback's three forms: (type) takes the callback off, (type, function[, object]) sets it.
void SetCallbackOff(GameObject* self, int type) { self->SetCallback(type, luabind::object(), luabind::object()); }
void SetCallbackFn(GameObject* self, int type, luabind::object function) { self->SetCallback(type, function, luabind::object()); }
void SetCallbackMethod(GameObject* self, int type, luabind::object function, luabind::object object)
{
    self->SetCallback(type, function, object);
}

// level.add_pp_effector / remove_pp_effector: the post-process effectors the scripts have on, by
// their ids (CActorCameraManager's pp effectors). The host is told of each; it draws none yet.
struct PostEffectors
{
    std::map<int, std::string> files;
};
PostEffectors& Effectors(Engine* e)
{
    std::shared_ptr<void>& kept = e->Singleton("pp_effectors");
    if (!kept)
        kept = std::make_shared<PostEffectors>();
    return *static_cast<PostEffectors*>(kept.get());
}
} // namespace

void ExportObjects(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    lua_State* L = engine.State();
    module(L)
    [
        class_<GameObject>("game_object")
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
            .def("dont_has_info", &ObjectDontHasInfo),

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
            if (!e)
                return;
            Effectors(e).files[id] = file ? file : "";
            e->GetHost().PostProcessEffector(id, file ? file : "", loop);
        }),
        def("remove_pp_effector", +[](lua_State* state, int id) {
            Engine* e = Engine::Get(state);
            if (e && Effectors(e).files.erase(id) > 0)
                e->GetHost().PostProcessEffector(id, std::string(), false);
        })
    ];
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
    objects.erase(object->desc.id);
}

void Engine::DestroyAllObjects()
{
    while (!objects.empty())
        DestroyObject(objects.begin()->second.get());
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
} // namespace noolith::script
