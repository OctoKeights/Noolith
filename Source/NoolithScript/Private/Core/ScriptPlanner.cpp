// The action planner's script classes (OpenXRay xrGame: action_planner_script.cpp,
// action_base_script.cpp, property_evaluator_script.cpp, action_planner_action_script.cpp,
// property_storage_script.cpp; xrAICore: script_world_property_script.cpp,
// script_world_state_script.cpp) with their wrappers (CScriptActionWrapper,
// CScriptActionPlannerWrapper, CScriptPropertyEvaluatorWrapper, CScriptActionPlannerActionWrapper),
// so the scripts' classes override what X-Ray lets them.

#include "Compiler.h"

#include "GameObject.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptPlanner.h"

#include <set>

namespace noolith::script
{
void ScriptActionPlanner::AddScriptAction(std::uint32_t id, ScriptAction* action)
{
    if (!action)
        return;
    if (!AddAction(id, action))
    {
        if (Engine* engine = Engine::Current())
            engine->Log(LogLevel::Error, "action_planner:add_action: the id " + std::to_string(id) + " is taken (" + action->m_action_name + ")");
        luabind::luabind_delete(action);
        return;
    }
    action->setup(m_object, &storage);
}

void ScriptActionPlanner::AddScriptEvaluator(std::uint32_t id, ScriptEvaluator* evaluator)
{
    if (!evaluator)
        return;
    if (!AddEvaluator(id, evaluator))
    {
        if (Engine* engine = Engine::Current())
            engine->Log(LogLevel::Error, "action_planner:add_evaluator: the id " + std::to_string(id) + " is taken (" + evaluator->m_evaluator_name + ")");
        luabind::luabind_delete(evaluator);
        return;
    }
    evaluator->setup(m_object, &storage);
}

ScriptAction* ScriptActionPlanner::ScriptActionById(std::uint32_t id) const { return dynamic_cast<ScriptAction*>(Action(id)); }

ScriptEvaluator* ScriptActionPlanner::ScriptEvaluatorById(std::uint32_t id) const { return dynamic_cast<ScriptEvaluator*>(Evaluator(id)); }

void ScriptActionPlanner::MissingEvaluator(std::uint32_t condition) const
{
    // X-Ray stops at a property no evaluator gives (a script's mistake); here it counts as false,
    // said once per property.
    static std::set<std::uint32_t> told;
    Engine* engine = Engine::Current();
    if (engine && told.insert(condition).second)
        engine->Log(LogLevel::Warning, "action_planner: no evaluator for the property " + std::to_string(condition));
}

namespace
{
// CScriptPropertyEvaluatorWrapper
class EvaluatorWrapper : public ScriptEvaluator, public luabind::wrap_base
{
public:
    EvaluatorWrapper() = default;
    explicit EvaluatorWrapper(GameObject* object) : ScriptEvaluator(object) {}
    EvaluatorWrapper(GameObject* object, const char* name) : ScriptEvaluator(object, name) {}

    void setup(GameObject* object, ai::PropertyStorage* storage) override { luabind::call_member<void>(this, "setup", object, storage); }
    static void setup_static(ScriptEvaluator* self, GameObject* object, ai::PropertyStorage* storage) { self->ScriptEvaluator::setup(object, storage); }
    bool evaluate() override { return luabind::call_member<bool>(this, "evaluate"); }
    static bool evaluate_static(ScriptEvaluator* self) { return self->ScriptEvaluator::evaluate(); }
};

// CScriptActionWrapper
class ActionWrapper : public ScriptAction, public luabind::wrap_base
{
public:
    ActionWrapper() = default;
    explicit ActionWrapper(GameObject* object) : ScriptAction(object) {}
    ActionWrapper(GameObject* object, const char* name) : ScriptAction(object, name) {}

    void setup(GameObject* object, ai::PropertyStorage* storage) override { luabind::call_member<void>(this, "setup", object, storage); }
    static void setup_static(ScriptAction* self, GameObject* object, ai::PropertyStorage* storage) { self->ScriptAction::setup(object, storage); }
    void initialize() override { luabind::call_member<void>(this, "initialize"); }
    static void initialize_static(ScriptAction* self) { self->ScriptAction::initialize(); }
    void execute() override { luabind::call_member<void>(this, "execute"); }
    static void execute_static(ScriptAction* self) { self->ScriptAction::execute(); }
    void finalize() override { luabind::call_member<void>(this, "finalize"); }
    static void finalize_static(ScriptAction* self) { self->ScriptAction::finalize(); }
    std::uint16_t weight(const ai::WorldState& state0, const ai::WorldState& state1) const override
    {
        return luabind::call_member<std::uint16_t>(const_cast<ActionWrapper*>(this), "weight", state0, state1);
    }
    static std::uint16_t weight_static(const ScriptAction* self, const ai::WorldState& state0, const ai::WorldState& state1)
    {
        return self->ScriptAction::weight(state0, state1);
    }
};

// CScriptActionPlannerWrapper
class PlannerWrapper : public ScriptActionPlanner, public luabind::wrap_base
{
public:
    void setup(GameObject* object) override { luabind::call_member<void>(this, "setup", object); }
    static void setup_static(ScriptActionPlanner* self, GameObject* object) { self->ScriptActionPlanner::setup(object); }
    void update() override { luabind::call_member<void>(this, "update"); }
    static void update_static(ScriptActionPlanner* self) { self->ScriptActionPlanner::update(); }
};

// CScriptActionPlannerActionWrapper
class PlannerActionWrapper : public ScriptPlannerAction, public luabind::wrap_base
{
public:
    PlannerActionWrapper() = default;
    explicit PlannerActionWrapper(GameObject* object) : ScriptPlannerAction(object) {}
    PlannerActionWrapper(GameObject* object, const char* name) : ScriptPlannerAction(object, name) {}

    void setup(GameObject* object, ai::PropertyStorage* parentStorage) override
    {
        luabind::call_member<void>(this, "setup", object, parentStorage);
    }
    static void setup_static(ScriptPlannerAction* self, GameObject* object, ai::PropertyStorage* parentStorage)
    {
        self->ScriptPlannerAction::setup(object, parentStorage);
    }
    void initialize() override { luabind::call_member<void>(this, "initialize"); }
    static void initialize_static(ScriptPlannerAction* self) { self->ScriptPlannerAction::initialize(); }
    void execute() override { luabind::call_member<void>(this, "execute"); }
    static void execute_static(ScriptPlannerAction* self) { self->ScriptPlannerAction::execute(); }
    void finalize() override { luabind::call_member<void>(this, "finalize"); }
    static void finalize_static(ScriptPlannerAction* self) { self->ScriptPlannerAction::finalize(); }
    std::uint16_t weight(const ai::WorldState& state0, const ai::WorldState& state1) const override
    {
        return luabind::call_member<std::uint16_t>(const_cast<PlannerActionWrapper*>(this), "weight", state0, state1);
    }
    static std::uint16_t weight_static(const ScriptPlannerAction* self, const ai::WorldState& state0, const ai::WorldState& state1)
    {
        return self->ScriptPlannerAction::weight(state0, state1);
    }
};

std::uint32_t PropertyCondition(const ai::WorldProperty* self) { return self->condition; }
bool PropertyValue(const ai::WorldProperty* self) { return self->value; }
void StateAdd(ai::WorldState* self, const ai::WorldProperty& property) { self->Add(property); }
void StateRemove(ai::WorldState* self, std::uint32_t condition) { self->Remove(condition); }
void StateClear(ai::WorldState* self) { self->Clear(); }
bool StateIncludes(const ai::WorldState* self, const ai::WorldState& other) { return self->Includes(other); }
const ai::WorldProperty* StateProperty(const ai::WorldState* self, std::uint32_t condition) { return self->Property(condition); }

void StorageSet(ai::PropertyStorage* self, std::uint32_t condition, bool value) { self->Set(condition, value); }
bool StorageGet(const ai::PropertyStorage* self, std::uint32_t condition) { return self->Get(condition); }

void ActionAddPrecondition(ScriptAction* self, const ai::WorldProperty& property) { self->AddCondition(property); }
void ActionAddEffect(ScriptAction* self, const ai::WorldProperty& property) { self->AddEffect(property); }
void ActionRemovePrecondition(ScriptAction* self, std::uint32_t condition) { self->RemoveCondition(condition); }
void ActionRemoveEffect(ScriptAction* self, std::uint32_t condition) { self->RemoveEffect(condition); }
void ActionSetWeight(ScriptAction* self, std::uint16_t value) { self->SetWeight(value); }
ai::PropertyStorage* ActionStorage(const ScriptAction* self) { return self->m_storage; }
GameObject* ActionObject(const ScriptAction* self) { return self->m_object; }
ai::PropertyStorage* EvaluatorStorage(const ScriptEvaluator* self) { return self->m_storage; }
GameObject* EvaluatorObject(const ScriptEvaluator* self) { return self->m_object; }

GameObject* PlannerObject(const ScriptActionPlanner* self) { return self->m_object; }
ai::PropertyStorage* PlannerStorage(ScriptActionPlanner* self) { return &self->storage; }
bool PlannerActual(const ScriptActionPlanner* self) { return self->Actual(); }
void PlannerAddAction(ScriptActionPlanner* self, std::uint32_t id, ScriptAction* action) { self->AddScriptAction(id, action); }
void PlannerRemoveAction(ScriptActionPlanner* self, std::uint32_t id) { self->RemoveAction(id); }
ScriptAction* PlannerGetAction(const ScriptActionPlanner* self, std::uint32_t id) { return self->ScriptActionById(id); }
void PlannerAddEvaluator(ScriptActionPlanner* self, std::uint32_t id, ScriptEvaluator* evaluator) { self->AddScriptEvaluator(id, evaluator); }
void PlannerRemoveEvaluator(ScriptActionPlanner* self, std::uint32_t id) { self->RemoveEvaluator(id); }
ScriptEvaluator* PlannerGetEvaluator(const ScriptActionPlanner* self, std::uint32_t id) { return self->ScriptEvaluatorById(id); }
std::uint32_t PlannerCurrentActionId(const ScriptActionPlanner* self) { return self->CurrentActionId(); }
ScriptAction* PlannerCurrentAction(const ScriptActionPlanner* self) { return self->ScriptActionById(self->CurrentActionId()); }
bool PlannerInitialized(const ScriptActionPlanner* self) { return self->Initialized(); }
void PlannerSetGoal(ScriptActionPlanner* self, const ai::WorldState* state)
{
    if (state)
        self->SetTarget(*state);
}
void PlannerClear(ScriptActionPlanner* self) { self->Clear(); }
void PlannerShow(const ScriptActionPlanner*, const char*) {} // LOG_ACTION's debug listing
ScriptActionPlanner* CastPlanner(ScriptAction* action) { return dynamic_cast<ScriptActionPlanner*>(action); }
} // namespace

void ExportPlanner(Engine& engine)
{
    using namespace luabind;
    using namespace luabind::policy;
    lua_State* L = engine.State();
    module(L)
    [
        class_<ai::WorldProperty>("world_property")
            .def(constructor<std::uint32_t, bool>())
            .def("condition", &PropertyCondition)
            .def("value", &PropertyValue)
            .def(const_self < other<ai::WorldProperty>())
            .def(const_self == other<ai::WorldProperty>()),

        class_<ai::WorldState>("world_state")
            .def(constructor<>())
            .def(constructor<const ai::WorldState&>())
            .def("add_property", &StateAdd)
            .def("remove_property", &StateRemove)
            .def("clear", &StateClear)
            .def("includes", &StateIncludes)
            .def("property", &StateProperty)
            .def(const_self < other<ai::WorldState>())
            .def(const_self == other<ai::WorldState>()),

        class_<ai::PropertyStorage>("property_storage")
            .def(constructor<>())
            .def("set_property", &StorageSet)
            .def("property", &StorageGet),

        class_<ScriptEvaluator, no_bases, default_holder, EvaluatorWrapper>("property_evaluator")
            .property("object", &EvaluatorObject)
            .property("storage", &EvaluatorStorage)
            .def(constructor<>())
            .def(constructor<GameObject*>())
            .def(constructor<GameObject*, const char*>())
            .def("setup", &ScriptEvaluator::setup, &EvaluatorWrapper::setup_static)
            .def("evaluate", &ScriptEvaluator::evaluate, &EvaluatorWrapper::evaluate_static),

        class_<ScriptEvaluatorConst, ScriptEvaluator>("property_evaluator_const")
            .def(constructor<bool>()),

        class_<ScriptAction, no_bases, default_holder, ActionWrapper>("action_base")
            .property("object", &ActionObject)
            .property("storage", &ActionStorage)
            .def(constructor<>())
            .def(constructor<GameObject*>())
            .def(constructor<GameObject*, const char*>())
            .def("add_precondition", &ActionAddPrecondition)
            .def("add_effect", &ActionAddEffect)
            .def("remove_precondition", &ActionRemovePrecondition)
            .def("remove_effect", &ActionRemoveEffect)
            .def("setup", &ScriptAction::setup, &ActionWrapper::setup_static)
            .def("initialize", &ScriptAction::initialize, &ActionWrapper::initialize_static)
            .def("execute", &ScriptAction::execute, &ActionWrapper::execute_static)
            .def("finalize", &ScriptAction::finalize, &ActionWrapper::finalize_static)
            .def("weight", &ScriptAction::weight, &ActionWrapper::weight_static)
            .def("set_weight", &ActionSetWeight),

        class_<ScriptActionPlanner, no_bases, default_holder, PlannerWrapper>("action_planner")
            .property("object", &PlannerObject)
            .property("storage", &PlannerStorage)
            .def(constructor<>())
            .def("actual", &PlannerActual)
            .def("setup", &ScriptActionPlanner::setup, &PlannerWrapper::setup_static)
            .def("update", &ScriptActionPlanner::update, &PlannerWrapper::update_static)
            .def("add_action", &PlannerAddAction, adopt<3>())
            .def("remove_action", &PlannerRemoveAction)
            .def("action", &PlannerGetAction)
            .def("add_evaluator", &PlannerAddEvaluator, adopt<3>())
            .def("remove_evaluator", &PlannerRemoveEvaluator)
            .def("evaluator", &PlannerGetEvaluator)
            .def("current_action_id", &PlannerCurrentActionId)
            .def("current_action", &PlannerCurrentAction)
            .def("initialized", &PlannerInitialized)
            .def("set_goal_world_state", &PlannerSetGoal)
            .def("clear", &PlannerClear)
            .def("show", &PlannerShow),

        class_<ScriptPlannerAction, bases<ScriptActionPlanner, ScriptAction>, default_holder, PlannerActionWrapper>("planner_action")
            .def(constructor<>())
            .def(constructor<GameObject*>())
            .def(constructor<GameObject*, const char*>())
            .def("setup", &ScriptPlannerAction::setup, &PlannerActionWrapper::setup_static)
            .def("initialize", &ScriptPlannerAction::initialize, &PlannerActionWrapper::initialize_static)
            .def("execute", &ScriptPlannerAction::execute, &PlannerActionWrapper::execute_static)
            .def("finalize", &ScriptPlannerAction::finalize, &PlannerActionWrapper::finalize_static)
            .def("weight", &ScriptPlannerAction::weight, &PlannerActionWrapper::weight_static),

        def("cast_planner", &CastPlanner)
    ];
}
} // namespace noolith::script
