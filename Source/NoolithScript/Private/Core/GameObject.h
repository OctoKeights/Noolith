#pragma once

// game_object (CScriptGameObject, the parts ported so far) and object_binder (CScriptBinderObject),
// for the script core's files that pass or keep level objects (ScriptObjects.cpp has the rest).
// Includes luabind: never include it where Unreal headers are.

#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include <cstdint>
#include <map>
#include <string>
#include <utility>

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

template <class... Args>
void GameObject::Callback(int type, Args&&... args) const
{
    auto it = callbacks.find(type);
    if (it == callbacks.end())
        return;
    // Copies: the callback may well set or take off callbacks itself.
    luabind::object function = it->second.function;
    const luabind::object self = it->second.self;
    try
    {
        if (self.is_valid())
            function(self, std::forward<Args>(args)...);
        else
            function(std::forward<Args>(args)...);
    }
    catch (const std::exception& e)
    {
        engine.Log(LogLevel::Error, "The callback " + std::to_string(type) + " of " + desc.name + ": " + e.what());
    }
}
} // namespace noolith::script
