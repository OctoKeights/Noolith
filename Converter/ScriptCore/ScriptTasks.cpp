// The tasks for the scripts (OpenXRay xrGame: GameTask_script.cpp, the task functions of
// script_game_object, CGameTaskManager's calls into the game): the library's tasks
// (NoolithData/Game/Tasks.h) with the games' functions as their conditions, the map's spots as
// their locations and the actor's task callback; the classes the scripts build tasks with
// (CGameTask, SGameTaskObjective, the task constants) and game_object's task functions.
#include "Compiler.h"
#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Game/Tasks.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiPda.h"
#include "ScriptCore.h"
#include <algorithm>
#include <memory>
#include <string>
#include <vector>

namespace noolith::script
{
namespace
{
constexpr uint16_t kTaskActorId = 0;

// The actor's tasks for an engine; the library asks the game and its scripts through it.
class TaskSystem final : public game::TaskHost
{
public:
    explicit TaskSystem(Engine& inEngine) : engine(inEngine), manager(*this) {}

    void EnsureLoaded()
    {
        if (loaded)
            return;
        loaded = true;
        Engine* e = &engine;
        manager.LoadDefinitions([e](const std::string& file, std::string& text) {
            std::string path = file;
            std::replace(path.begin(), path.end(), '\\', '/');
            return e->GetHost().ReadFile(e->ConfigDir() + "/" + path, text);
        });
    }

    // TaskHost
    uint64_t GameTime() override { return engine.GetHost().GameTime(); }
    bool HasInfo(const std::string& info) override
    {
        const ALifeSimulator* alife = engine.ALife();
        return alife && alife->HasInfo(kTaskActorId, info.c_str());
    }
    void GiveInfo(const std::string& info) override { TransferInfoPortion(engine, kTaskActorId, info.c_str(), true); }
    bool Check(const std::string& name, const std::string& taskId) override
    {
        const luabind::object function = Function(name, taskId);
        if (!function.is_valid())
            return false;
        try
        {
            const luabind::object result = luabind::call_function<luabind::object>(function, taskId.c_str());
            if (!result.is_valid() || luabind::type(result) == LUA_TNIL)
                return false;
            return luabind::type(result) != LUA_TBOOLEAN || luabind::object_cast<bool>(result);
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, name + " (task [" + taskId + "]): " + e.what());
            return false;
        }
    }
    void Call(const std::string& name, const std::string& taskId) override
    {
        const luabind::object function = Function(name, taskId);
        if (!function.is_valid())
            return;
        try
        {
            luabind::call_function<void>(function, taskId.c_str());
        }
        catch (const std::exception& e)
        {
            engine.Log(LogLevel::Error, name + " (task [" + taskId + "]): " + e.what());
        }
    }
    void AddMapLocation(const std::string& type, uint16_t objectId, const std::string& hint, const std::string&) override
    {
        Engine::MapSpot& spot = engine.MapSpots()[objectId][type];
        ++spot.count;
        if (!hint.empty())
            spot.hint = hint;
        spot.serializable = true;
    }
    void RemoveMapLocation(const std::string& type, uint16_t objectId) override
    {
        auto object = engine.MapSpots().find(objectId);
        if (object == engine.MapSpots().end())
            return;
        auto spot = object->second.find(type);
        if (spot == object->second.end())
            return;
        if (spot->second.count <= 1)
            object->second.erase(spot);
        else
            --spot->second.count;
        if (object->second.empty())
            engine.MapSpots().erase(object);
    }
    void StateChanged(game::GameTask& task, game::TaskObjective* objective, game::TaskState state) override
    {
        GameObject* actor = engine.FindObject(kTaskActorId);
        const int callback = actor ? ScriptCallbackId(engine.State(), "task_state") : -1;
        if (callback < 0)
            return;
        if (objective)
            actor->Callback(callback, &task, objective, static_cast<int>(state));
        else
            actor->Callback(callback, &task, static_cast<int>(state));
    }
    uint16_t StoryObject(const std::string& storyName) override
    {
        // The scripts' story_ids table gives the number, the simulator the object.
        const ALifeSimulator* alife = engine.ALife();
        if (!alife)
            return game::kNoTaskObject;
        const luabind::object table = luabind::globals(engine.State())["story_ids"];
        if (!table.is_valid() || (luabind::type(table) != LUA_TTABLE && luabind::type(table) != LUA_TUSERDATA))
            return game::kNoTaskObject;
        const luabind::object value = table[storyName.c_str()];
        if (!value.is_valid() || luabind::type(value) != LUA_TNUMBER)
            return game::kNoTaskObject;
        const ServerDynamicObject* object = alife->StoryObject(static_cast<uint32_t>(luabind::object_cast<int>(value)));
        return object ? object->id : game::kNoTaskObject;
    }
    void Error(const std::string& message) override { engine.Log(LogLevel::Error, message); }

    Engine& engine;
    game::TaskManager manager;
    bool loaded = false;

private:
    luabind::object Function(const std::string& name, const std::string& taskId)
    {
        lua_State* L = engine.State();
        const int top = lua_gettop(L);
        int index = 0;
        luabind::object function;
        if (engine.FunctionObject(name, LUA_TFUNCTION, index))
            function = luabind::object(luabind::from_stack(L, index));
        else
            engine.Log(LogLevel::Error, "Cannot find script function [" + name + "] described in task [" + taskId + "]");
        lua_settop(L, top);
        return function;
    }
};

TaskSystem& TaskSystemOf(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("tasks");
    if (!kept)
        kept = std::make_shared<TaskSystem>(engine);
    TaskSystem& system = *static_cast<TaskSystem*>(kept.get());
    system.EnsureLoaded();
    return system;
}

// The engine a task object's function works on (the objects carry no Lua state to find it by).
TaskSystem* CurrentTasks()
{
    Engine* engine = Engine::Current();
    return engine ? &TaskSystemOf(*engine) : nullptr;
}

struct TaskConstants
{
};

void ObjectiveRemoveMapLocations(game::TaskObjective* self, bool notify)
{
    if (TaskSystem* tasks = CurrentTasks())
        self->RemoveMapLocations(*tasks, notify);
}
void ObjectiveChangeMapLocation(game::TaskObjective* self, const char* location, int objectId)
{
    if (TaskSystem* tasks = CurrentTasks())
        self->ChangeMapLocation(*tasks, location, static_cast<uint16_t>(objectId));
}
void ObjectiveCreateMapLocation(game::TaskObjective* self, bool onLoad)
{
    if (TaskSystem* tasks = CurrentTasks())
        self->CreateMapLocation(*tasks, onLoad);
}
void TaskLoad(game::GameTask* self, const char* id)
{
    if (TaskSystem* tasks = CurrentTasks())
        tasks->manager.LoadTask(*self, id ? id : "");
}
void TaskAddObjective(game::GameTask* self, const game::TaskObjective* objective)
{
    if (objective)
        self->AddObjective(*objective);
}
game::TaskObjective* TaskGetObjective(game::GameTask* self, int objectiveIdx)
{
    return &self->Objective(static_cast<uint16_t>(objectiveIdx));
}
int TaskObjectivesCount(const game::GameTask* self) { return self->ObjectiveCount(false); }
int TaskObjectivesCountWithout(const game::GameTask* self, bool withoutRoot) { return self->ObjectiveCount(withoutRoot); }

// give_task: the task the scripts made is the manager's from here on (they go on using it), and
// goes back the way luabind made it.
void ActorGiveTaskTimer(GameObject* self, game::GameTask* task, uint32_t timeToComplete, bool, uint32_t timer)
{
    if (!task)
        return;
    std::shared_ptr<game::GameTask> kept(task, [](game::GameTask* t) { luabind::luabind_delete(t); });
    TaskSystemOf(self->GetEngine()).manager.Give(std::move(kept), timeToComplete, timer);
}
void ActorGiveTask(GameObject* self, game::GameTask* task, uint32_t timeToComplete, bool checkExisting)
{
    ActorGiveTaskTimer(self, task, timeToComplete, checkExisting, 0);
}
game::GameTask* ActorGetTask(GameObject* self, const char* id, bool onlyInProgress)
{
    return TaskSystemOf(self->GetEngine()).manager.Has(id ? id : "", onlyInProgress);
}
void ActorSetActiveTask(GameObject* self, game::GameTask* task)
{
    TaskSystemOf(self->GetEngine()).manager.SetActiveTask(task);
}
bool ActorIsActiveTask(GameObject* self, game::GameTask* task)
{
    game::TaskManager& manager = TaskSystemOf(self->GetEngine()).manager;
    return task && (task == manager.ActiveTask(game::TaskType::Storyline) || task == manager.ActiveTask(game::TaskType::Additional) ||
                       task == manager.ActiveTask(game::TaskType::Insignificant));
}
int ActorGetTaskState(GameObject* self, const char* id, int objectiveIdx)
{
    const game::GameTask* task = TaskSystemOf(self->GetEngine()).manager.Has(id ? id : "", true);
    if (!task)
        return static_cast<int>(game::TaskState::Dummy);
    if (objectiveIdx < 0 || objectiveIdx >= task->ObjectiveCount())
    {
        self->GetEngine().Log(LogLevel::Error, std::string("wrong objective num ") + (id ? id : ""));
        return static_cast<int>(game::TaskState::Dummy);
    }
    return static_cast<int>(task->Objective(static_cast<uint16_t>(objectiveIdx)).state);
}
int ActorGetTaskStateRoot(GameObject* self, const char* id) { return ActorGetTaskState(self, id, game::kRootObjective); }
void ActorSetTaskState(GameObject* self, int state, const char* id, int objectiveIdx)
{
    TaskSystemOf(self->GetEngine()).manager.SetState(id ? id : "", static_cast<game::TaskState>(state), static_cast<uint16_t>(objectiveIdx));
}
void ActorSetTaskStateRoot(GameObject* self, int state, const char* id) { ActorSetTaskState(self, state, id, game::kRootObjective); }
} // namespace

game::TaskManager& Engine::Tasks()
{
    return TaskSystemOf(*this).manager;
}

void Engine::UpdateTasks()
{
    game::TaskManager& manager = TaskSystemOf(*this).manager;
    manager.Update();

    // The PDA's task page: the active tasks, and the map's locations where their objects are.
    if (!IsGameUiActive() || !HasGameUi())
        return;
    ui::PdaWnd* pda = GameUi().GetPda();
    if (!pda)
        return;
    manager.AllowMultipleTasks(pda->HasSecondaryTaskItem());
    {
        // The key that shows the active tasks over the screen.
        const game::GameTask* story = manager.ActiveTask(game::TaskType::Storyline);
        const game::GameTask* extra = manager.ActiveTask(game::TaskType::Additional);
        GameUi().SetActiveTaskTexts(story ? story->title : std::string(), story ? story->description : std::string(), extra ? extra->title : std::string(),
            extra ? extra->description : std::string());
    }
    if (!GameUi().IsPdaShown())
        return;
    const auto View = [&](game::TaskType type) {
        ui::PdaWnd::TaskView view;
        if (const game::GameTask* task = manager.ActiveTask(type))
        {
            view.has = true;
            view.title = task->title;
            view.icon = task->iconTexture;
        }
        return view;
    };
    pda->SetActiveTasks(View(game::TaskType::Storyline), View(game::TaskType::Additional));
    ui::MapWnd* map = pda->GetMap();
    ALifeSimulator* simulator = ALife();
    if (!map || !simulator)
        return;
    std::vector<ui::MapWnd::Spot> spots;
    for (const auto& [id, types] : MapSpots())
    {
        const ServerDynamicObject* object = simulator->Object(id);
        const char* level = object ? simulator->LevelName(simulator->LevelOfVertex(object->gameVertexId)) : nullptr;
        if (!level || !*level)
            continue;
        for (const auto& [type, spot] : types)
        {
            ui::MapWnd::Spot shown;
            shown.type = type;
            shown.level = level;
            shown.x = object->position.x;
            shown.z = object->position.z;
            shown.hint = spot.hint;
            spots.push_back(std::move(shown));
        }
    }
    map->SetSpots(std::move(spots));
}

void ExportTasks(Engine& engine, luabind::class_<GameObject>& gameObject)
{
    using namespace luabind;
    using namespace luabind::policy;
    module(engine.State())
    [
        class_<TaskConstants>("task")
            .enum_("task_state")
            [
                value("fail", static_cast<int>(game::TaskState::Fail)),
                value("in_progress", static_cast<int>(game::TaskState::InProgress)),
                value("completed", static_cast<int>(game::TaskState::Completed)),
                value("task_dummy", static_cast<int>(game::TaskState::Dummy))
            ]
            .enum_("task_type")
            [
                value("storyline", static_cast<int>(game::TaskType::Storyline)),
                value("additional", static_cast<int>(game::TaskType::Additional)),
                value("insignificant", static_cast<int>(game::TaskType::Insignificant))
            ],
        class_<game::TaskObjective>("SGameTaskObjective")
            .def(constructor<game::GameTask*, int>())
            .def("get_idx", &game::TaskObjective::GetIdx)
            .def("get_title", &game::TaskObjective::GetTitle)
            .def("set_title", &game::TaskObjective::SetTitle)
            .def("get_description", &game::TaskObjective::GetDescription)
            .def("set_description", &game::TaskObjective::SetDescription)
            .def("set_article_id", &game::TaskObjective::SetArticleId)
            .def("set_article_key", &game::TaskObjective::SetArticleKey)
            .def("get_icon_name", &game::TaskObjective::GetIconName)
            .def("set_icon_name", &game::TaskObjective::SetIconName)
            .def("get_state", &game::TaskObjective::GetState)
            .def("get_type", &game::TaskObjective::GetType)
            .def("set_type", &game::TaskObjective::SetType)
            .def("get_map_location", &game::TaskObjective::GetMapLocation)
            .def("get_map_object_id", &game::TaskObjective::GetMapObjectId)
            .def("set_map_hint", &game::TaskObjective::SetMapHint)
            .def("set_map_location", &game::TaskObjective::SetMapLocation)
            .def("set_map_object_id", &game::TaskObjective::SetMapObjectId)
            .def("set_object_id", &game::TaskObjective::SetMapObjectId) // Shadow of Chernobyl's name for it
            .def_readwrite("def_ml_enabled", &game::TaskObjective::defLocationEnabled)
            .def("remove_map_locations", &ObjectiveRemoveMapLocations)
            .def("change_map_location", &ObjectiveChangeMapLocation)
            .def("create_map_location", &ObjectiveCreateMapLocation)
            .def("add_complete_info", &game::TaskObjective::AddCompleteInfo)
            .def("add_complete_func", &game::TaskObjective::AddCompleteFunc)
            .def("add_on_complete_info", &game::TaskObjective::AddOnCompleteInfo)
            .def("add_on_complete_func", &game::TaskObjective::AddOnCompleteFunc)
            .def("add_fail_info", &game::TaskObjective::AddFailInfo)
            .def("add_fail_func", &game::TaskObjective::AddFailFunc)
            .def("add_on_fail_info", &game::TaskObjective::AddOnFailInfo)
            .def("add_on_fail_func", &game::TaskObjective::AddOnFailFunc),
        class_<game::GameTask, game::TaskObjective>("CGameTask")
            .def(constructor<>())
            .def("load", &TaskLoad)
            .def("get_id", &game::GameTask::GetId)
            .def("set_id", &game::GameTask::SetId)
            .def("get_priority", &game::GameTask::GetPriority)
            .def("set_priority", &game::GameTask::SetPriority)
            .def("add_objective", &TaskAddObjective)
            .def("get_objective", &TaskGetObjective)
            .def("get_objectives_cnt", &TaskObjectivesCount)
            .def("get_objectives_cnt", &TaskObjectivesCountWithout)
    ];
    gameObject
        .def("give_task", &ActorGiveTaskTimer, adopt<2>())
        .def("give_task", &ActorGiveTask, adopt<2>())
        .def("get_task", &ActorGetTask)
        .def("set_active_task", &ActorSetActiveTask)
        .def("is_active_task", &ActorIsActiveTask)
        .def("get_task_state", &ActorGetTaskState)
        .def("get_task_state", &ActorGetTaskStateRoot)
        .def("set_task_state", &ActorSetTaskState)
        .def("set_task_state", &ActorSetTaskStateRoot);
}
} // namespace noolith::script
