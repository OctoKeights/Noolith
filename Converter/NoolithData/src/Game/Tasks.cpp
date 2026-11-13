#include "NoolithData/Game/Tasks.h"

#include "NoolithData/Ui/UiXml.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>

namespace noolith::game
{
namespace
{
std::string TaskChildText(const ui::XmlNode& node, const char* name)
{
    const ui::XmlNode* child = node.Child(name);
    return child ? child->text : std::string();
}

void TaskSequence(const ui::XmlNode& node, const char* name, std::vector<std::string>& out)
{
    out.clear();
    for (const auto& child : node.children)
        if (child->name == name)
            out.push_back(child->text);
}

float TaskAttributeFloat(const ui::XmlNode& node, const char* name)
{
    const std::string* a = node.Attribute(name);
    return a ? static_cast<float>(std::atof(a->c_str())) : 0.0f;
}

bool SameNoCase(const std::string& a, const char* b)
{
    size_t i = 0;
    for (; i < a.size() && b[i]; ++i)
        if (std::tolower(static_cast<unsigned char>(a[i])) != std::tolower(static_cast<unsigned char>(b[i])))
            return false;
    return i == a.size() && !b[i];
}

// CheckInfo: there are some and the actor knows them all.
bool KnowsAll(TaskHost& host, const std::vector<std::string>& infos)
{
    bool result = false;
    for (const std::string& info : infos)
    {
        result = host.HasInfo(info);
        if (!result)
            break;
    }
    return result;
}

// CheckFunctions: there are some and they all hold.
bool AllHold(TaskHost& host, const std::vector<std::string>& functions, const std::string& taskId)
{
    bool result = false;
    for (const std::string& function : functions)
    {
        result = !function.empty() && host.Check(function, taskId);
        if (!result)
            break;
    }
    return result;
}

size_t TypeIndex(TaskType type)
{
    const size_t index = static_cast<size_t>(type);
    return index < static_cast<size_t>(TaskType::Count) ? index : 0;
}
} // namespace

void TaskObjective::ChangeStateCallback(TaskHost& host)
{
    if (!parent)
        return;
    if (static_cast<TaskObjective*>(parent) == this)
        parent->ChangeTaskStateCallback(host);
    else
        host.StateChanged(*parent, this, state);
}

void TaskObjective::SetTaskState(TaskHost& host, TaskState newState)
{
    state = newState;
    if (state == TaskState::Fail || state == TaskState::Completed)
    {
        RemoveMapLocations(host, false);
        finishTime = host.GameTime();
        const std::string taskId = parent ? parent->id : std::string();
        // Copies: what they do may well change the task.
        const std::vector<std::string> infos = state == TaskState::Fail ? infosOnFail : infosOnComplete;
        const std::vector<std::string> functions = state == TaskState::Fail ? functionsOnFail : functionsOnComplete;
        for (const std::string& info : infos)
            host.GiveInfo(info);
        for (const std::string& function : functions)
            if (!function.empty())
                host.Call(function, taskId);
    }
    ChangeStateCallback(host);
}

TaskState TaskObjective::UpdateState(TaskHost& host) const
{
    // A task with a time limit fails when it runs out.
    if (idx == kRootObjective && receiveTime != timeToComplete && host.GameTime() > timeToComplete)
        return TaskState::Fail;
    const std::string taskId = parent ? parent->id : std::string();
    if (KnowsAll(host, failInfos) || AllHold(host, failFunctions, taskId))
        return TaskState::Fail;
    if (KnowsAll(host, completeInfos) || AllHold(host, completeFunctions, taskId))
        return TaskState::Completed;
    return state;
}

void TaskObjective::CreateMapLocation(TaskHost& host, bool onLoad)
{
    if (mapObjectId == kNoTaskObject || mapLocation.empty())
        return;
    if (!onLoad)
        host.AddMapLocation(mapLocation, mapObjectId, mapHint, parent ? parent->id : std::string());
    onMap = true;
}

void TaskObjective::RemoveMapLocations(TaskHost& host, bool notify)
{
    if (onMap && !notify)
        host.RemoveMapLocation(mapLocation, mapObjectId);
    mapLocation.clear();
    onMap = false;
    mapObjectId = kNoTaskObject;
}

void TaskObjective::ChangeMapLocation(TaskHost& host, const char* newLocation, uint16_t newObjectId)
{
    RemoveMapLocations(host, false);
    mapLocation = newLocation ? newLocation : "";
    mapObjectId = newObjectId;
    state = TaskState::InProgress;
    CreateMapLocation(host, false);
}

TaskObjective& GameTask::Objective(uint16_t objectiveIdx)
{
    if (objectiveIdx == kRootObjective || objectiveIdx > objectives.size())
        return *this;
    return objectives[objectiveIdx - 1u];
}

const TaskObjective& GameTask::Objective(uint16_t objectiveIdx) const
{
    if (objectiveIdx == kRootObjective || objectiveIdx > objectives.size())
        return *this;
    return objectives[objectiveIdx - 1u];
}

void GameTask::SetActiveObjective(uint16_t objectiveIdx)
{
    if (objectiveIdx == kRootObjective && !objectives.empty())
        objectiveIdx = 1;
    activeObjective = objectiveIdx;
}

void GameTask::SetObjectiveState(TaskHost& host, TaskState newState, uint16_t objectiveIdx)
{
    Objective(objectiveIdx).SetTaskState(host, newState);
    if (objectiveIdx == kRootObjective)
        for (size_t i = 0; i < objectives.size(); ++i) // by index: the callbacks may add objectives
            if (objectives[i].state == TaskState::InProgress)
                objectives[i].SetTaskState(host, newState);
}

bool GameTask::HasObjectiveInProgress() const
{
    for (const TaskObjective& objective : objectives)
        if (objective.state == TaskState::InProgress)
            return true;
    return false;
}

void GameTask::OnArrived(TaskHost& host)
{
    SetActiveObjective(kRootObjective);
    state = TaskState::InProgress;
    if (type == TaskType::Dummy)
        type = TaskType::Storyline;
    for (TaskObjective& objective : objectives)
    {
        objective.state = TaskState::InProgress;
        if (objective.type == TaskType::Dummy)
            objective.type = TaskType::Storyline;
    }
    read = false;
    CreateMapLocation(host, false);
    // Shadow of Chernobyl's objectives have map locations of their own, shown unless hidden.
    for (TaskObjective& objective : objectives)
        if (objective.defLocationEnabled)
            objective.CreateMapLocation(host, false);
}

const TaskObjective& GameTask::LinkedObjective() const
{
    return Objective(activeObjective);
}

void GameTask::ChangeTaskStateCallback(TaskHost& host)
{
    host.StateChanged(*this, objectives.empty() ? nullptr : this, state);
}

void GameTask::AddObjective(const TaskObjective& objective)
{
    objectives.push_back(objective);
    objectives.back().parent = this;
}

TaskManager::TaskManager(TaskHost& inHost) : host(inHost) {}
TaskManager::~TaskManager() = default;

bool TaskManager::LoadDefinitions(const ReadFileFn& read)
{
    definitionNodes.clear();
    definitions = std::make_unique<ui::XmlReader>();
    const ui::XmlReadFileFn xmlRead = [&read](const std::string& path, std::string& text) {
        const std::string prefix = "configs/";
        return read(path.rfind(prefix, 0) == 0 ? path.substr(prefix.size()) : path, text);
    };
    if (!definitions->Load(xmlRead, "gameplay", "game_tasks", false) || !definitions->Root())
    {
        definitions.reset();
        return false;
    }
    for (const auto& node : definitions->Root()->children)
        if (node->name == "game_task")
            if (const std::string* id = node->Attribute("id"))
                definitionNodes.emplace(*id, node.get()); // the first with an id
    return !definitionNodes.empty();
}

bool TaskManager::HasDefinition(const std::string& id) const
{
    return definitionNodes.count(id) != 0;
}

std::vector<std::string> TaskManager::DefinitionIds() const
{
    std::vector<std::string> ids;
    for (const auto& entry : definitionNodes)
        ids.push_back(entry.first);
    return ids;
}

bool TaskManager::LoadTask(GameTask& task, const std::string& id)
{
    // CGameTask::Load
    task.id = id;
    const auto found = definitionNodes.find(id);
    if (found == definitionNodes.end())
    {
        host.Error("there is no game task " + id);
        return false;
    }
    const ui::XmlNode& node = *found->second;
    task.title = TaskChildText(node, "title");
    const std::string* prio = node.Attribute("prio");
    task.priority = prio ? static_cast<uint32_t>(std::atoi(prio->c_str())) : 0xFFFFFFFFu;

    int number = 0;
    for (const auto& child : node.children)
    {
        if (child->name != "objective")
            continue;
        const ui::XmlNode& o = *child;
        TaskObjective made(&task, number);
        TaskObjective& objective = number == 0 ? static_cast<TaskObjective&>(task) : made;
        objective.description = TaskChildText(o, "text");
        const std::string article = TaskChildText(o, "article");
        if (!article.empty())
            objective.articleId = article;
        if (const std::string* key = o.Attribute("key"))
            objective.articleKey = *key;
        if (number == 0)
        {
            objective.iconTexture = TaskChildText(o, "icon");
            // An icon cut from the tasks' icon sheet names its rectangle; any other is a texture of its own.
            if (const ui::XmlNode* icon = o.Child("icon"); icon && SameNoCase(objective.iconTexture, "ui\\ui_icons_task"))
            {
                objective.iconRect[0] = TaskAttributeFloat(*icon, "x");
                objective.iconRect[1] = TaskAttributeFloat(*icon, "y");
                objective.iconRect[2] = TaskAttributeFloat(*icon, "width");
                objective.iconRect[3] = TaskAttributeFloat(*icon, "height");
            }
        }
        objective.mapLocation = TaskChildText(o, "map_location_type");
        const std::string storyName = TaskChildText(o, "object_story_id");
        objective.defLocationEnabled = std::atoi(TaskChildText(o, "map_location_hidden").c_str()) == 0;
        objective.mapObjectId = kNoTaskObject;
        if (const ui::XmlNode* location = o.Child("map_location_type"))
            if (const std::string* hint = location->Attribute("hint"))
                objective.mapHint = *hint;
        if (!storyName.empty())
            objective.mapObjectId = host.StoryObject(storyName);
        TaskSequence(o, "infoportion_complete", objective.completeInfos);
        TaskSequence(o, "infoportion_fail", objective.failInfos);
        TaskSequence(o, "infoportion_set_complete", objective.infosOnComplete);
        TaskSequence(o, "infoportion_set_fail", objective.infosOnFail);
        TaskSequence(o, "function_complete", objective.completeFunctions);
        TaskSequence(o, "function_fail", objective.failFunctions);
        TaskSequence(o, "function_call_complete", objective.functionsOnComplete);
        TaskSequence(o, "function_call_fail", objective.functionsOnFail);
        if (number != 0)
            task.AddObjective(made);
        ++number;
    }
    return true;
}

void TaskManager::Sort()
{
    std::stable_sort(tasks.begin(), tasks.end(),
        [](const std::shared_ptr<GameTask>& a, const std::shared_ptr<GameTask>& b) { return a->priority > b->priority; });
}

GameTask* TaskManager::Has(const std::string& id, bool onlyInProgress)
{
    for (const std::shared_ptr<GameTask>& task : tasks)
        if (task->id == id && (!onlyInProgress || task->state == TaskState::InProgress))
            return task.get();
    return nullptr;
}

GameTask* TaskManager::Give(const std::string& id, uint32_t timeToCompleteSeconds, bool checkExisting, uint32_t timerSeconds)
{
    if (checkExisting && Has(id, false))
        return nullptr;
    auto task = std::make_shared<GameTask>();
    if (!LoadTask(*task, id))
        return nullptr;
    return Give(std::move(task), timeToCompleteSeconds, timerSeconds);
}

GameTask* TaskManager::Give(std::shared_ptr<GameTask> task, uint32_t timeToCompleteSeconds, uint32_t timerSeconds)
{
    if (!task)
        return nullptr;
    if (Has(task->id, true))
    {
        host.Error("task [" + task->id + "] already inprocess");
        refused.push_back(std::move(task)); // the scripts may still hold it
        return nullptr;
    }
    changed = true;
    GameTask* t = task.get();
    tasks.push_back(std::move(task));
    t->receiveTime = host.GameTime();
    t->timeToComplete = t->receiveTime + static_cast<uint64_t>(timeToCompleteSeconds) * 1000u;
    t->timerFinish = t->receiveTime + static_cast<uint64_t>(timerSeconds) * 1000u;
    Sort();
    t->OnArrived(host);

    if (!multipleTasks)
        SetActiveTask(t);
    else if (t->type == TaskType::Storyline || t->type == TaskType::Additional)
    {
        const GameTask* active = ActiveTask(t->type);
        if (!active || active->priority > t->priority)
            SetActiveTask(t);
    }
    pdaChanged = true;
    t->ChangeTaskStateCallback(host);
    return t;
}

void TaskManager::SetState(GameTask* task, TaskState state, uint16_t objectiveIdx)
{
    if (!task)
        return;
    changed = true;
    const TaskType type = multipleTasks ? task->type : TaskType::Storyline;
    task->SetObjectiveState(host, state, objectiveIdx);

    const bool isRoot = objectiveIdx == kRootObjective;
    const bool isActiveObjective = task->ActiveObjective() == objectiveIdx;
    if ((isRoot || !task->HasObjectiveInProgress()) && ActiveTask() == task)
        activeTaskId[TypeIndex(type)].clear();
    else if (!isRoot && isActiveObjective && objectiveIdx != task->ObjectiveCount(true))
        task->SetActiveObjective(static_cast<uint16_t>(objectiveIdx + 1)); // on to the next objective
    pdaChanged = true;
}

void TaskManager::SetState(const std::string& id, TaskState state, uint16_t objectiveIdx)
{
    const bool objectiveSpecified = objectiveIdx != kRootObjective;
    GameTask* task = Has(id, objectiveSpecified);
    if (!task)
    {
        host.Error("actor does not has task [" + id + "]" + (objectiveSpecified ? "" : " or it is completed"));
        return;
    }
    if (objectiveIdx >= task->ObjectiveCount())
    {
        host.Error("task [" + id + "] has no objective " + std::to_string(objectiveIdx));
        return;
    }
    SetState(task, state, objectiveIdx);
}

void TaskManager::Update()
{
    if (tasks.empty())
        return;
    // A copy: what a task's completion does may give or sort tasks.
    const std::vector<std::shared_ptr<GameTask>> current = tasks;
    for (const std::shared_ptr<GameTask>& task : current)
    {
        if (task->state != TaskState::InProgress)
            continue;
        for (uint16_t i = 0; i < task->ObjectiveCount(); ++i)
        {
            const TaskObjective& objective = task->Objective(i);
            if (objective.state != TaskState::InProgress)
                continue;
            const TaskState now = objective.UpdateState(host);
            if (now == TaskState::Fail || now == TaskState::Completed)
                SetState(task.get(), now, i);
        }
    }
    if (changed)
        UpdateActiveTask();
}

void TaskManager::UpdateActiveTask()
{
    Sort();
    for (uint32_t i = 0; i < static_cast<uint32_t>(TaskType::Count); ++i)
    {
        const TaskType type = static_cast<TaskType>(i);
        if (ActiveTask(type) || (type != TaskType::Storyline && !multipleTasks))
            continue;
        for (const std::shared_ptr<GameTask>& task : tasks)
            if (task->state == TaskState::InProgress && task->type == type)
            {
                SetActiveTask(task.get());
                break;
            }
    }
    changed = false;
}

GameTask* TaskManager::ActiveTask(TaskType type)
{
    if (type != TaskType::Storyline && !multipleTasks)
        return nullptr;
    const std::string& id = activeTaskId[TypeIndex(type)];
    return id.empty() ? nullptr : Has(id, true);
}

void TaskManager::SetActiveTask(GameTask* task, uint16_t objectiveIdx)
{
    if (!task)
        return;
    const TaskType type = multipleTasks ? task->type : TaskType::Storyline;
    activeTaskId[TypeIndex(type)] = task->id;
    task->SetActiveObjective(objectiveIdx);
    changed = true;
    task->read = true;
}

void TaskManager::SetActiveTask(GameTask* task)
{
    if (task)
        SetActiveTask(task, task->ActiveObjective());
}
} // namespace noolith::game
