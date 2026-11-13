#pragma once
// X-Ray's tasks (OpenXRay xrGame: SGameTaskObjective, CGameTask, CGameTaskManager): a task with
// its title, description, icon, map location and objectives, the conditions that complete or fail
// it (info portions and script functions) and what its completion or failure does; the tasks the
// actor has, the active one of each type, and their update each frame. Tasks come from
// gameplay\game_tasks.xml by id (Shadow of Chernobyl, Clear Sky) or are built by the scripts (all
// three games). What the game and its scripts answer comes through TaskHost. Plain C++, no Unreal,
// no Lua.
#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith::ui
{
class XmlReader;
struct XmlNode;
} // namespace noolith::ui

namespace noolith::game
{
enum class TaskState : uint32_t
{
    Fail = 0,
    InProgress = 1,
    Completed = 2,
    Dummy = 0xFFFF
};
enum class TaskType : uint32_t
{
    Storyline = 0,
    Additional = 1,
    Insignificant = 2,
    Count = 3,
    Dummy = 0xFFFF
};
constexpr uint16_t kRootObjective = 0; // the task itself
constexpr uint16_t kNoTaskObject = 0xFFFF;

class GameTask;
struct TaskObjective;

/** What the tasks ask of the game and its scripts. */
class TaskHost
{
public:
    virtual ~TaskHost() = default;
    /** Level().GetGameTime(): game time in milliseconds. */
    virtual uint64_t GameTime() = 0;
    /** The actor's info portions. */
    virtual bool HasInfo(const std::string& info) = 0;
    virtual void GiveInfo(const std::string& info) = 0;
    /** A condition function(task id). One that can't be found doesn't hold. */
    virtual bool Check(const std::string& function, const std::string& taskId) = 0;
    /** A function(task id) run as the task completes or fails. */
    virtual void Call(const std::string& function, const std::string& taskId) = 0;
    /** CMapManager::AddMapLocation for a task (kept across saves), and its removal. */
    virtual void AddMapLocation(const std::string& type, uint16_t objectId, const std::string& hint, const std::string& taskId) = 0;
    virtual void RemoveMapLocation(const std::string& type, uint16_t objectId) = 0;
    /**
     * The actor's task callback: (task, objective, state) for a task with objectives of its own or
     * one of those objectives, (task, state) with objective nullptr for a task without.
     */
    virtual void StateChanged(GameTask& task, TaskObjective* objective, TaskState state) = 0;
    /** The object a story id's name stands for (the scripts' story_ids table); kNoTaskObject if none. */
    virtual uint16_t StoryObject(const std::string& storyName) = 0;
    virtual void Error(const std::string& message) { (void)message; }
};

/** SGameTaskObjective: a task's objective; the task itself is its own first one (the root). */
struct TaskObjective
{
    TaskObjective() = default;
    TaskObjective(GameTask* inParent, int inIdx) : parent(inParent), idx(static_cast<uint16_t>(inIdx)) {}

    GameTask* parent = nullptr;
    uint16_t idx = kRootObjective;
    TaskState state = TaskState::Dummy;
    TaskType type = TaskType::Dummy;
    std::string title, description;
    std::string articleId, articleKey;
    std::string iconTexture;
    float iconRect[4] = {0.0f, 0.0f, 0.0f, 0.0f}; // x, y, width, height on the icon texture; all 0: the texture's own
    std::string mapHint, mapLocation;
    uint16_t mapObjectId = 0;
    bool defLocationEnabled = false;
    bool onMap = false; // its map location is on the map (m_linked_map_location)
    uint64_t receiveTime = 0, finishTime = 0, timeToComplete = 0, timerFinish = 0;
    std::vector<std::string> completeInfos, failInfos, infosOnComplete, infosOnFail;
    std::vector<std::string> completeFunctions, failFunctions, functionsOnComplete, functionsOnFail;

    /** Completing or failing takes its map location off, gives its info portions and calls its functions. */
    NOOLITH_DATA_API void SetTaskState(TaskHost& host, TaskState newState);
    /** What its conditions say now: failed, completed, or the state it has. */
    NOOLITH_DATA_API TaskState UpdateState(TaskHost& host) const;
    NOOLITH_DATA_API void CreateMapLocation(TaskHost& host, bool onLoad);
    NOOLITH_DATA_API void RemoveMapLocations(TaskHost& host, bool notify);
    NOOLITH_DATA_API void ChangeMapLocation(TaskHost& host, const char* newLocation, uint16_t newObjectId);
    /** The actor's task callback for it. */
    NOOLITH_DATA_API void ChangeStateCallback(TaskHost& host);

    // For the scripts.
    int GetIdx() const { return idx; }
    const char* GetTitle() const { return title.c_str(); }
    void SetTitle(const char* s) { title = s ? s : ""; }
    const char* GetDescription() const { return description.c_str(); }
    void SetDescription(const char* s) { description = s ? s : ""; }
    void SetArticleId(const char* s) { articleId = s ? s : ""; }
    void SetArticleKey(const char* s) { articleKey = s ? s : ""; }
    const char* GetIconName() const { return iconTexture.c_str(); }
    void SetIconName(const char* s) { iconTexture = s ? s : ""; }
    int GetState() const { return static_cast<int>(state); }
    int GetType() const { return static_cast<int>(type); }
    void SetType(int t) { type = static_cast<TaskType>(t); }
    const char* GetMapLocation() const { return mapLocation.c_str(); }
    int GetMapObjectId() const { return mapObjectId; }
    void SetMapHint(const char* s) { mapHint = s ? s : ""; }
    void SetMapLocation(const char* s) { mapLocation = s ? s : ""; }
    void SetMapObjectId(int id) { mapObjectId = static_cast<uint16_t>(id); }
    void AddCompleteInfo(const char* s) { completeInfos.emplace_back(s ? s : ""); }
    void AddCompleteFunc(const char* s) { completeFunctions.emplace_back(s ? s : ""); }
    void AddOnCompleteInfo(const char* s) { infosOnComplete.emplace_back(s ? s : ""); }
    void AddOnCompleteFunc(const char* s) { functionsOnComplete.emplace_back(s ? s : ""); }
    void AddFailInfo(const char* s) { failInfos.emplace_back(s ? s : ""); }
    void AddFailFunc(const char* s) { failFunctions.emplace_back(s ? s : ""); }
    void AddOnFailInfo(const char* s) { infosOnFail.emplace_back(s ? s : ""); }
    void AddOnFailFunc(const char* s) { functionsOnFail.emplace_back(s ? s : ""); }
};

/** CGameTask. Stays where it is made (its objectives point back at it). */
class GameTask : public TaskObjective
{
public:
    GameTask() : TaskObjective(this, kRootObjective) {}
    GameTask(const GameTask&) = delete;
    GameTask& operator=(const GameTask&) = delete;

    std::string id;
    uint32_t priority = 0;
    bool read = false;

    NOOLITH_DATA_API TaskObjective& Objective(uint16_t objectiveIdx);
    NOOLITH_DATA_API const TaskObjective& Objective(uint16_t objectiveIdx) const;
    /** With the task itself counted as the first, unless withoutRoot. */
    uint16_t ObjectiveCount(bool withoutRoot = false) const { return static_cast<uint16_t>(objectives.size() + (withoutRoot ? 0 : 1)); }
    uint16_t ActiveObjective() const { return activeObjective; }
    NOOLITH_DATA_API void SetActiveObjective(uint16_t objectiveIdx);
    /** The objective's state; the task's own state also goes to its objectives still in progress. */
    NOOLITH_DATA_API void SetObjectiveState(TaskHost& host, TaskState newState, uint16_t objectiveIdx);
    NOOLITH_DATA_API bool HasObjectiveInProgress() const;
    /** The actor receives it: in progress with its objectives, its map location made. */
    NOOLITH_DATA_API void OnArrived(TaskHost& host);
    /** The objective whose map location the task points at: the active one's. */
    NOOLITH_DATA_API const TaskObjective& LinkedObjective() const;
    NOOLITH_DATA_API void ChangeTaskStateCallback(TaskHost& host);

    // For the scripts.
    const char* GetId() const { return id.c_str(); }
    void SetId(const char* s) { id = s ? s : ""; }
    int GetPriority() const { return static_cast<int>(priority); }
    void SetPriority(int p) { priority = static_cast<uint32_t>(p); }
    /** add_objective: a copy of it, as the task's next objective. */
    NOOLITH_DATA_API void AddObjective(const TaskObjective& objective);

private:
    std::vector<TaskObjective> objectives;
    uint16_t activeObjective = kRootObjective;
};

/** CGameTaskManager: the actor's tasks. */
class TaskManager
{
public:
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;
    NOOLITH_DATA_API explicit TaskManager(TaskHost& inHost);
    NOOLITH_DATA_API ~TaskManager();
    /** gameplay\game_tasks.xml (read reads a file relative to the configs folder); false if the game has none. */
    NOOLITH_DATA_API bool LoadDefinitions(const ReadFileFn& read);
    NOOLITH_DATA_API bool HasDefinition(const std::string& id) const;
    NOOLITH_DATA_API std::vector<std::string> DefinitionIds() const;
    /** CGameTask::Load: fills the task from its definition; false if there is none. */
    NOOLITH_DATA_API bool LoadTask(GameTask& task, const std::string& id);

    /** The PDA shows a second, additional task beside the storyline one (its layout decides). */
    void AllowMultipleTasks(bool allow) { multipleTasks = allow; }
    /** The first task with the id; onlyInProgress: one still in progress. */
    NOOLITH_DATA_API GameTask* Has(const std::string& id, bool onlyInProgress);
    /** GiveGameTaskToActor by id (from the definitions); nullptr if the actor has had it already. */
    NOOLITH_DATA_API GameTask* Give(const std::string& id, uint32_t timeToCompleteSeconds, bool checkExisting = true, uint32_t timerSeconds = 0);
    /** GiveGameTaskToActor: the manager keeps the task. nullptr (the task kept aside) if one with its id is in progress. */
    NOOLITH_DATA_API GameTask* Give(std::shared_ptr<GameTask> task, uint32_t timeToCompleteSeconds, uint32_t timerSeconds = 0);
    NOOLITH_DATA_API void SetState(GameTask* task, TaskState state, uint16_t objectiveIdx = kRootObjective);
    NOOLITH_DATA_API void SetState(const std::string& id, TaskState state, uint16_t objectiveIdx = kRootObjective);
    /** UpdateTasks: every task and objective in progress is checked; the active tasks are chosen again if need be. */
    NOOLITH_DATA_API void Update();
    NOOLITH_DATA_API GameTask* ActiveTask(TaskType type = TaskType::Storyline);
    NOOLITH_DATA_API void SetActiveTask(GameTask* task, uint16_t objectiveIdx);
    NOOLITH_DATA_API void SetActiveTask(GameTask* task);
    /** The tasks, the highest priority value first. */
    const std::vector<std::shared_ptr<GameTask>>& Tasks() const { return tasks; }
    /** True once after anything the PDA shows changed. */
    bool TakePdaChanged()
    {
        const bool was = pdaChanged;
        pdaChanged = false;
        return was;
    }

private:
    void UpdateActiveTask();
    void Sort();

    TaskHost& host;
    std::unique_ptr<ui::XmlReader> definitions;
    std::map<std::string, const ui::XmlNode*> definitionNodes;
    std::vector<std::shared_ptr<GameTask>> tasks;
    std::vector<std::shared_ptr<GameTask>> refused;
    std::string activeTaskId[3];
    bool multipleTasks = false;
    bool changed = true;
    bool pdaChanged = false;
};
} // namespace noolith::game
