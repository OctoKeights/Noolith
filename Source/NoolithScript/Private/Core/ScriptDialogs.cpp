// The dialogues for the scripts (OpenXRay xrGame: PhraseDialog_script.cpp, PhraseScript.cpp's calls
// into the scripts, CInventoryOwner's info portions and talking, CActor::RunTalkDialog): the
// library's dialogs (NoolithData/Game/Dialog.h) with the games' functions as their conditions,
// actions and texts, the classes the scripts build dialogs with (CPhraseDialog, CPhrase,
// CPhraseScript), game_object's talking functions, and what receiving an info portion does.
#include "Compiler.h"
#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Game/Characters.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Game/Tasks.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiTalk.h"
#include "ScriptCore.h"
#include "ScriptMath.h"
#include <algorithm>
#include <memory>
#include <string>
#include <vector>

namespace noolith::script
{
namespace
{
constexpr uint16_t kActorId = 0;

// The dialogs and the one talk there can be, for an engine; the library asks the scripts through it.
class DialogSystem final : public game::DialogHost
{
public:
    explicit DialogSystem(Engine& inEngine) : engine(inEngine), talk(library, *this) {}

    void EnsureLoaded()
    {
        if (loaded)
            return;
        loaded = true;
        Ini* system = engine.SystemIni();
        if (!system)
            return;
        Engine* e = &engine;
        const auto read = [e](const std::string& file, std::string& text) {
            std::string path = file;
            std::replace(path.begin(), path.end(), '\\', '/');
            return e->GetHost().ReadFile(e->ConfigDir() + "/" + path, text);
        };
        infos.Load(*system, read);
        library.Load(*system, read);
    }

    // The function "namespace.name" (its script loaded if need be); invalid if there is none.
    luabind::object Function(const std::string& name, const char* what, const std::string& dialog, const std::string& phrase)
    {
        lua_State* L = engine.State();
        const int top = lua_gettop(L);
        int index = 0;
        luabind::object function;
        if (engine.FunctionObject(name, LUA_TFUNCTION, index))
            function = luabind::object(luabind::from_stack(L, index));
        else
            engine.Log(LogLevel::Error, std::string("Cannot find ") + what + " [" + name + "] for phrase [" + phrase + "] of dialog [" + dialog + "]");
        lua_settop(L, top);
        return function;
    }

    void Failed(const std::string& name, const std::string& dialog, const std::string& phrase, const char* message)
    {
        engine.Log(LogLevel::Error, name + " (dialog [" + dialog + "], phrase [" + phrase + "]): " + message);
    }

    // DialogHost
    bool HasInfo(const std::string& info) override
    {
        const ALifeSimulator* alife = engine.ALife();
        return alife && alife->HasInfo(kActorId, info.c_str());
    }
    void TransferInfo(const std::string& info, bool give) override { TransferInfoPortion(engine, kActorId, info.c_str(), give); }
    bool Precondition(const std::string& name, uint16_t speaker1, uint16_t speaker2, const std::string& dialog, const std::string& phrase,
        const std::string& next) override
    {
        const luabind::object function = Function(name, "phrase precondition", dialog, phrase);
        if (!function.is_valid())
            return true; // as X-Ray: a condition that can't be found doesn't stand in the way
        try
        {
            const luabind::object result = luabind::call_function<luabind::object>(function, engine.FindObject(speaker1),
                engine.FindObject(speaker2), dialog.c_str(), phrase.c_str(), next.c_str());
            if (!result.is_valid() || luabind::type(result) == LUA_TNIL)
                return false;
            return luabind::type(result) != LUA_TBOOLEAN || luabind::object_cast<bool>(result);
        }
        catch (const std::exception& e)
        {
            Failed(name, dialog, phrase, e.what());
            return false;
        }
    }
    void Action(const std::string& name, uint16_t speaker1, uint16_t speaker2, const std::string& dialog, const std::string& phrase) override
    {
        const luabind::object function = Function(name, "action function", dialog, phrase);
        if (!function.is_valid())
            return;
        try
        {
            luabind::call_function<void>(function, engine.FindObject(speaker1), engine.FindObject(speaker2), dialog.c_str(), phrase.c_str());
        }
        catch (const std::exception& e)
        {
            Failed(name, dialog, phrase, e.what());
        }
    }
    std::string PhraseText(const std::string& name, uint16_t speaker, const std::string& dialog, const std::string& phrase) override
    {
        const luabind::object function = Function(name, "phrase text function", dialog, phrase);
        if (!function.is_valid())
            return std::string();
        try
        {
            return Text(luabind::call_function<luabind::object>(function, engine.FindObject(speaker), dialog.c_str(), phrase.c_str()));
        }
        catch (const std::exception& e)
        {
            Failed(name, dialog, phrase, e.what());
            return std::string();
        }
    }
    std::string ScriptText(const std::string& name, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
        const std::string& phrase) override
    {
        const luabind::object function = Function(name, "phrase script text", dialog, phrase);
        if (!function.is_valid())
            return std::string();
        try
        {
            return Text(luabind::call_function<luabind::object>(function, engine.FindObject(speaker1), engine.FindObject(speaker2),
                dialog.c_str(), phrase.c_str()));
        }
        catch (const std::exception& e)
        {
            Failed(name, dialog, phrase, e.what());
            return std::string();
        }
    }
    void InitDialog(const std::string& name, game::DialogData& dialog) override
    {
        const luabind::object function = Function(name, "init function", dialog.id, "");
        if (!function.is_valid())
            return;
        try
        {
            luabind::call_function<void>(function, &dialog);
        }
        catch (const std::exception& e)
        {
            Failed(name, dialog.id, "", e.what());
        }
    }
    std::vector<std::string> ActorInfoDialogs() override
    {
        std::vector<std::string> dialogs;
        const ALifeSimulator* alife = engine.ALife();
        if (const std::vector<std::string>* known = alife ? alife->KnownInfos(kActorId) : nullptr)
            for (const std::string& info : *known)
                if (const game::InfoPortion* portion = infos.Find(info))
                    dialogs.insert(dialogs.end(), portion->dialogs.begin(), portion->dialogs.end());
        return dialogs;
    }
    int Attitude(uint16_t from, uint16_t to) override
    {
        ALifeSimulator* alife = engine.ALife();
        return alife ? alife->GeneralGoodwill(from, to) : 0;
    }
    int Random(int n) override
    {
        // Park-Miller, as the simulator's own: the talk's choices repeat from one run to the next.
        randomState = static_cast<uint32_t>((static_cast<uint64_t>(randomState) * 48271u) % 2147483647u);
        return n > 0 ? static_cast<int>(randomState % static_cast<uint32_t>(n)) : 0;
    }
    void Error(const std::string& message) override { engine.Log(LogLevel::Error, message); }

    Engine& engine;
    game::InfoPortionLibrary infos;
    game::DialogLibrary library;
    game::Talk talk;
    bool loaded = false;
    bool breakDisabled = false;
    uint32_t randomState = 0x2545F49u;

private:
    static std::string Text(const luabind::object& value)
    {
        if (!value.is_valid() || luabind::type(value) != LUA_TSTRING)
            return std::string();
        lua_State* L = value.interpreter();
        value.push(L);
        const char* text = lua_tostring(L, -1);
        std::string out = text ? text : "";
        lua_pop(L, 1);
        return out;
    }
};

DialogSystem& Dialogs(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("dialogs");
    if (!kept)
        kept = std::make_shared<DialogSystem>(engine);
    DialogSystem& system = *static_cast<DialogSystem*>(kept.get());
    system.EnsureLoaded();
    return system;
}

// The name the talk window writes for a speaker: their character's, translated.
std::string SpeakerName(Engine& engine, uint16_t id)
{
    ALifeSimulator* alife = engine.ALife();
    const ServerTraderAbstract* trader = alife ? dynamic_cast<const ServerTraderAbstract*>(alife->Object(id)) : nullptr;
    const std::string name = trader ? trader->characterName : std::string();
    return engine.HasUiContext() ? engine.UiContext().strings.Translate(name) : name;
}

// CPhraseDialog::AddPhrase for the scripts: the new phrase, nil when its id is there already.
game::Phrase* DialogAddPhrase(game::DialogData* self, const char* text, const char* phraseId, const char* previousId, int goodwillLevel)
{
    return self->AddPhrase(text, phraseId, previousId, goodwillLevel);
}

bool ObjectIsTalking(const GameObject* self)
{
    const game::Talk& talk = Dialogs(self->GetEngine()).talk;
    return talk.Active() && (self->id() == talk.Actor() || self->id() == talk.Partner());
}

void ObjectStopTalk(GameObject* self)
{
    if (ObjectIsTalking(self))
        self->GetEngine().StopTalk();
}

// CScriptGameObject::RunTalkDialog: the actor starts a talk with someone, whether they offered or not.
void ObjectRunTalkDialog(GameObject* self, GameObject* partner, bool disableBreak)
{
    Engine& engine = self->GetEngine();
    if (self->id() != kActorId)
    {
        engine.Log(LogLevel::Error, "run_talk_dialog applicable only for actor");
        return;
    }
    if (partner && engine.StartTalk(partner->id()))
        Dialogs(engine).breakDisabled = disableBreak;
}
void ObjectRunTalkDialog1(GameObject* self, GameObject* partner) { ObjectRunTalkDialog(self, partner, false); }

void ObjectSwitchToTalk(GameObject*) {} // X-Ray's does nothing either

const char* ObjectStartDialog(const GameObject* self)
{
    return self->GetEngine().Keep(self->GetEngine().StartDialogOf(self->id()));
}

// give_talk_message's forms (Shadow of Chernobyl's with the icon's rectangle as x, y, width, height).
void TalkMessage(GameObject* self, const char* caption, const char* text, const char* texture, const float rect[4], const char* templateName)
{
    Dialogs(self->GetEngine()).talk.AddIconedMessage(caption ? caption : "", text ? text : "", texture ? texture : "", rect,
        templateName ? templateName : "");
}
void GiveTalkMessageRect(GameObject* self, const char* text, const char* texture, Frect rect, const char* templateName)
{
    const float r[4] = {rect.x1, rect.y1, rect.x1 + rect.x2, rect.y1 + rect.y2};
    TalkMessage(self, nullptr, text, texture, r, templateName);
}
void GiveTalkMessage(GameObject* self, const char* text, const char* texture, const char* templateName)
{
    TalkMessage(self, nullptr, text, texture, nullptr, templateName);
}
void GiveTalkMessage2(GameObject* self, const char* caption, const char* text, const char* texture, const char* templateName)
{
    TalkMessage(self, caption, text, texture, nullptr, templateName);
}
} // namespace

bool TransferInfoPortion(Engine& engine, uint16_t id, const char* info, bool give)
{
    ALifeSimulator* alife = engine.ALife();
    if (!alife || !info || !*info)
        return false;
    DialogSystem& dialogs = Dialogs(engine);
    if (give)
    {
        // CInventoryOwner::OnReceiveInfo: known from now on; its actions run; the portions it
        // makes stale go.
        if (alife->HasInfo(id, info))
            return false;
        alife->GiveInfo(id, info);
        const std::string name = info;
        GameObject* object = engine.FindObject(id);
        if (const game::InfoPortion* portion = dialogs.infos.Find(name))
        {
            for (const std::string& action : portion->actions)
            {
                if (action.empty())
                    continue;
                const luabind::object function = dialogs.Function(action, "info portion action", "", name);
                if (!function.is_valid())
                    continue;
                try
                {
                    luabind::call_function<void>(function, object, static_cast<const char*>(nullptr));
                }
                catch (const std::exception& e)
                {
                    engine.Log(LogLevel::Error, action + " (info portion " + name + "): " + e.what());
                }
            }
            for (const std::string& stale : portion->disables)
                TransferInfoPortion(engine, id, stale.c_str(), false);
            // CActor::AddGameTask: Shadow of Chernobyl's info portions give tasks.
            if (id == kActorId)
                for (const std::string& task : portion->tasks)
                    engine.Tasks().Give(task, 0);
        }
        if (id == kActorId)
        {
            // CActor::OnReceiveInfo: the actor's info callback, and the talk's questions looked at again.
            if (object)
            {
                const int callback = ScriptCallbackId(engine.State(), "inventory_info");
                if (callback >= 0)
                    object->Callback(callback, object, name.c_str());
            }
            dialogs.talk.NeedUpdateQuestions();
        }
        return true;
    }
    if (!alife->HasInfo(id, info))
        return false;
    alife->DisableInfo(id, info);
    if (id == kActorId)
        dialogs.talk.NeedUpdateQuestions();
    return true;
}

std::string Engine::StartDialogOf(uint16_t id)
{
    // CAI_PhraseDialogManager's start dialog: the one the scripts set, else the character's.
    if (const GameObject* object = FindObject(id); object && !object->startDialog.empty())
        return object->startDialog;
    ALifeSimulator* simulator = ALife();
    if (const ServerTraderAbstract* trader = simulator ? dynamic_cast<const ServerTraderAbstract*>(simulator->Object(id)) : nullptr;
        trader && !trader->specificCharacter.empty())
        if (const game::SpecificCharacter* character = simulator->Characters().Find(trader->specificCharacter))
            return character->startDialog;
    return std::string();
}

bool Engine::StartTalk(uint16_t partnerId)
{
    // CActor::RunTalkDialog: the person is asked (CInventoryOwner::OfferTalk: talking allowed,
    // both alive), then the talk window's start (CUITalkWnd::InitTalkDialog).
    GameObject* actor = FindObject(kActorId);
    GameObject* partner = FindObject(partnerId);
    if (!actor || !partner || partnerId == kActorId)
        return false;
    if (!partner->talkEnabled || !partner->alive() || !actor->alive())
        return false;
    DialogSystem& dialogs = Dialogs(*this);
    if (dialogs.library.Count() == 0)
        return false;
    std::vector<std::string> actorDialogs;
    ALifeSimulator* simulator = ALife();
    if (const ServerTraderAbstract* trader = simulator ? dynamic_cast<const ServerTraderAbstract*>(simulator->Object(partnerId)) : nullptr;
        trader && !trader->specificCharacter.empty())
        if (const game::SpecificCharacter* character = simulator->Characters().Find(trader->specificCharacter))
            actorDialogs = character->actorDialogs;
    dialogs.breakDisabled = !partner->breakTalkAllowed;
    dialogs.talk.Start(kActorId, partnerId, StartDialogOf(partnerId), std::move(actorDialogs));
    if (!dialogs.talk.Active())
        return false;
    // CUIGameSP::StartTalk: the talk window over the game.
    if (IsGameUiActive())
        if (ui::TalkWnd* window = GameUi().GetTalkWnd())
        {
            window->onStop = [this] { StopTalk(); };
            window->onTrade = [this, partnerId] { StartTrade(partnerId); };
            GameUi().ShowTalk(&dialogs.talk, SpeakerName(*this, kActorId), SpeakerName(*this, partnerId), dialogs.breakDisabled,
                partner->tradeEnabled);
        }
    return true;
}

void Engine::StopTalk()
{
    StopTrade();
    Dialogs(*this).talk.Stop();
    if (HasGameUi())
        GameUi().HideTalk();
}

game::Talk& Engine::Talk()
{
    return Dialogs(*this).talk;
}

bool Engine::TalkBreakDisabled()
{
    return Dialogs(*this).breakDisabled;
}

void ExportDialogs(Engine& engine, luabind::class_<GameObject>& gameObject)
{
    using namespace luabind;
    module(engine.State())
    [
        class_<game::DialogScript>("CPhraseScript")
            .def("AddPrecondition", &game::DialogScript::AddPrecondition)
            .def("AddAction", &game::DialogScript::AddAction)
            .def("AddHasInfo", &game::DialogScript::AddHasInfo)
            .def("AddDontHasInfo", &game::DialogScript::AddDontHasInfo)
            .def("AddGiveInfo", &game::DialogScript::AddGiveInfo)
            .def("AddDisableInfo", &game::DialogScript::AddDisableInfo)
            .def("SetScriptText", &game::DialogScript::SetScriptText),
        class_<game::Phrase>("CPhrase")
            .def("GetPhraseScript", &game::Phrase::GetPhraseScript),
        class_<game::DialogData>("CPhraseDialog")
            .def("AddPhrase", &DialogAddPhrase)
    ];
    gameObject
        .def("is_talking", &ObjectIsTalking)
        .def("stop_talk", &ObjectStopTalk)
        .def("run_talk_dialog", &ObjectRunTalkDialog)
        .def("run_talk_dialog", &ObjectRunTalkDialog1)
        .def("switch_to_talk", &ObjectSwitchToTalk)
        .def("get_start_dialog", &ObjectStartDialog)
        .def("give_talk_message", &GiveTalkMessageRect)
        .def("give_talk_message", &GiveTalkMessage)
        .def("give_talk_message2", &GiveTalkMessage2);
}
} // namespace noolith::script
