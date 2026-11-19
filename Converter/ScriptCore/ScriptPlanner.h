#pragma once

// The action planner as the scripts see it (OpenXRay xrGame: CScriptActionPlanner, CScriptActionBase,
// CScriptPropertyEvaluator, CActionPlannerAction and their script wrappers): the library's planner
// (NoolithData/ActionPlanner.h) with the objects they work for, so the scripts' classes derived from
// action_planner, action_base, property_evaluator and planner_action override setup, evaluate,
// initialize, execute, finalize, weight and update. ScriptPlanner.cpp exports them.
//
// A planner owns its actions and evaluators (add_action and add_evaluator adopt them); they were
// made through luabind, so they go back through luabind too (luabind_delete), the engine's own as
// well (made with luabind_new).

#include "LuaInclude.h"
#include "NoolithData/ActionPlanner.h"

#include <cstdint>
#include <string>

namespace noolith::script
{
class GameObject;

// property_evaluator (CPropertyEvaluator<CScriptGameObject>)
class ScriptEvaluator : public ai::PlannerEvaluator
{
public:
    ScriptEvaluator() = default;
    explicit ScriptEvaluator(GameObject* object, const char* name = "") : m_object(object), m_evaluator_name(name ? name : "") {}

    virtual void setup(GameObject* object, ai::PropertyStorage* storage)
    {
        m_object = object;
        m_storage = storage;
    }
    virtual bool evaluate() { return false; }
    bool Evaluate() final { return evaluate(); }

    GameObject* m_object = nullptr;
    ai::PropertyStorage* m_storage = nullptr;
    std::string m_evaluator_name;
};

// property_evaluator_const (CPropertyEvaluatorConst): always the same value.
class ScriptEvaluatorConst : public ScriptEvaluator
{
public:
    explicit ScriptEvaluatorConst(bool inValue) : constant(inValue) {}
    bool evaluate() override { return constant; }

private:
    bool constant;
};

// action_base (CActionBase<CScriptGameObject>)
class ScriptAction : public ai::PlannerAction
{
public:
    ScriptAction() = default;
    explicit ScriptAction(GameObject* object, const char* name = "") : m_object(object), m_action_name(name ? name : "") {}

    virtual void setup(GameObject* object, ai::PropertyStorage* storage)
    {
        m_object = object;
        m_storage = storage;
    }
    virtual void initialize() { firstTime = true; }
    virtual void execute() { firstTime = false; }
    virtual void finalize() {}
    virtual std::uint16_t weight(const ai::WorldState& state0, const ai::WorldState& state1) const
    {
        return ai::PlannerAction::Weight(state0, state1);
    }

    void Initialize() final { initialize(); }
    void Execute() final { execute(); }
    void Finalize() final { finalize(); }
    std::uint16_t Weight(const ai::WorldState& to, const ai::WorldState& from) const final { return weight(to, from); }

    /** CActionBase::first_time: initialized, not executed yet. */
    bool FirstTime() const { return firstTime; }

    GameObject* m_object = nullptr;
    ai::PropertyStorage* m_storage = nullptr;
    std::string m_action_name;

private:
    bool firstTime = false;
};

// action_planner (CActionPlanner<CScriptGameObject>)
class ScriptActionPlanner : public ai::ActionPlanner
{
public:
    ScriptActionPlanner() = default;
    ~ScriptActionPlanner() override { Clear(); }

    virtual void setup(GameObject* object)
    {
        Reset();
        m_object = object;
    }
    virtual void update() { Update(); }

    /** add_operator: adopted, then set up with the planner's object and storage. */
    void AddScriptAction(std::uint32_t id, ScriptAction* action);
    void AddScriptEvaluator(std::uint32_t id, ScriptEvaluator* evaluator);
    ScriptAction* ScriptActionById(std::uint32_t id) const;
    ScriptEvaluator* ScriptEvaluatorById(std::uint32_t id) const;

    GameObject* m_object = nullptr;

protected:
    void ReleaseAction(ai::PlannerAction* action) override { luabind::luabind_delete(action); }
    void ReleaseEvaluator(ai::PlannerEvaluator* evaluator) override { luabind::luabind_delete(evaluator); }
    void MissingEvaluator(std::uint32_t condition) const override;
};

// planner_action (CActionPlannerAction): an action that is a planner of its own, its goal its effects.
class ScriptPlannerAction : public ScriptActionPlanner, public ScriptAction
{
public:
    ScriptPlannerAction() = default;
    explicit ScriptPlannerAction(GameObject* object, const char* name = "") : ScriptAction(object, name) {}

    void setup(GameObject* object, ai::PropertyStorage* parentStorage) override
    {
        ScriptActionPlanner::setup(object);
        ScriptAction::setup(object, parentStorage);
        SetTarget(Effects());
    }
    void initialize() override { ScriptAction::initialize(); }
    void execute() override
    {
        ScriptAction::execute();
        update();
    }
    void finalize() override
    {
        ScriptAction::finalize();
        ai::ActionPlanner::Finalize();
    }
};
} // namespace noolith::script
