// The patrol paths as the scripts see them (OpenXRay xrAICore/Navigation/PatrolPath:
// CPatrolPathParams, exported as "patrol"): a path of all.spawn by name, its points' positions,
// names, flags, level and game vertices; level.patrol_path_exists.

#include "Compiler.h"

#include "LuaInclude.h"
#include "NoolithData/Game/AllSpawn.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include <cmath>

namespace noolith::script
{
namespace
{
enum PatrolStart
{
    StartFirst = 0,
    StartLast,
    StartNearest,
    StartPoint,
    StartNext,
    StartDummy = -1
};
enum PatrolRoute
{
    RouteStop = 0,
    RouteContinue,
    RouteDummy = -1
};

const game::PatrolPath* FindPath(lua_State* L, const char* name)
{
    Engine* engine = Engine::Get(L);
    const game::AllSpawn* spawn = engine ? engine->Spawn() : nullptr;
    if (!spawn || !name)
        return nullptr;
    const auto& patrols = spawn->Patrols();
    auto it = patrols.find(name);
    return it == patrols.end() ? nullptr : &it->second;
}

// CPatrolPathParams
class ScriptPatrol
{
public:
    ScriptPatrol(lua_State* L, const char* name) : pathName(name ? name : ""), path(FindPath(L, name))
    {
        if (!path)
            if (Engine* engine = Engine::Get(L))
                engine->Log(LogLevel::Error, "There is no patrol path " + pathName);
    }
    ScriptPatrol(lua_State* L, const char* name, int) : ScriptPatrol(L, name) {}
    ScriptPatrol(lua_State* L, const char* name, int, int) : ScriptPatrol(L, name) {}
    ScriptPatrol(lua_State* L, const char* name, int, int, bool) : ScriptPatrol(L, name) {}
    ScriptPatrol(lua_State* L, const char* name, int, int, bool, uint32_t) : ScriptPatrol(L, name) {}

    uint32_t count() const { return path ? static_cast<uint32_t>(path->points.size()) : 0; }
    uint32_t level_vertex_id(uint32_t index) const { return Valid(index) ? path->points[index].levelVertex : 0xFFFFFFFFu; }
    uint16_t game_vertex_id(uint32_t index) const { return Valid(index) ? path->points[index].gameVertex : 0xFFFF; }
    Fvector point(uint32_t index) const
    {
        Fvector v;
        if (Valid(index))
            v.set(path->points[index].position[0], path->points[index].position[1], path->points[index].position[2]);
        return v;
    }
    const char* name(uint32_t index) const { return Valid(index) ? path->points[index].name.c_str() : ""; }
    uint32_t index(const char* pointName) const
    {
        if (path && pointName)
            for (uint32_t i = 0; i < path->points.size(); ++i)
                if (path->points[i].name == pointName)
                    return i;
        return 0xFFFFFFFFu;
    }
    uint32_t get_nearest(const Fvector& where) const
    {
        uint32_t best = 0xFFFFFFFFu;
        float bestDistance = 1e30f;
        for (uint32_t i = 0; i < count(); ++i)
        {
            const float* p = path->points[i].position;
            const float dx = p[0] - where.x, dy = p[1] - where.y, dz = p[2] - where.z;
            const float d = dx * dx + dy * dy + dz * dz;
            if (d < bestDistance)
            {
                bestDistance = d;
                best = i;
            }
        }
        return best;
    }
    bool flag(uint32_t index, uint8_t flagIndex) const { return Valid(index) && flagIndex < 32 && (path->points[index].flags & (1u << flagIndex)) != 0; }
    // CPatrolPathParams::flags: the point's flags as a flags32.
    Flags<uint32_t> flags(uint32_t index) const
    {
        Flags<uint32_t> result;
        result.flags = Valid(index) ? path->points[index].flags : 0;
        return result;
    }
    bool terminal(uint32_t index) const
    {
        if (!Valid(index))
            return true;
        for (const game::PatrolPath::Link& l : path->links)
            if (l.from == index)
                return false;
        return true;
    }

private:
    bool Valid(uint32_t index) const { return path && index < path->points.size(); }

    std::string pathName;
    const game::PatrolPath* path = nullptr;
};

bool PatrolPathExists(lua_State* L, const char* name) { return FindPath(L, name) != nullptr; }

} // namespace

void ExportPatrol(Engine& engine)
{
    using namespace luabind;
    module(engine.State())
    [
        class_<ScriptPatrol>("patrol")
            .enum_("start")
            [
                value("start", int(StartFirst)),
                value("stop", int(StartLast)),
                value("nearest", int(StartNearest)),
                value("custom", int(StartPoint)),
                value("next", int(StartNext)),
                value("dummy", int(StartDummy))
            ]
            .enum_("stop")
            [
                value("stop", int(RouteStop)),
                value("continue", int(RouteContinue)),
                value("dummy", int(RouteDummy))
            ]
            .def(constructor<lua_State*, const char*>())
            .def(constructor<lua_State*, const char*, int>())
            .def(constructor<lua_State*, const char*, int, int>())
            .def(constructor<lua_State*, const char*, int, int, bool>())
            .def(constructor<lua_State*, const char*, int, int, bool, uint32_t>())
            .def("count", &ScriptPatrol::count)
            .def("level_vertex_id", &ScriptPatrol::level_vertex_id)
            .def("game_vertex_id", &ScriptPatrol::game_vertex_id)
            .def("point", &ScriptPatrol::point)
            .def("name", &ScriptPatrol::name)
            .def("index", &ScriptPatrol::index)
            .def("get_nearest", &ScriptPatrol::get_nearest)
            .def("flag", &ScriptPatrol::flag)
            .def("flags", &ScriptPatrol::flags)
            .def("terminal", &ScriptPatrol::terminal),

        namespace_("level")
        [
            def("patrol_path_exists", &PatrolPathExists)
        ]
    ];
}
} // namespace noolith::script
