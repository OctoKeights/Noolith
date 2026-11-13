#pragma once
// The talk window (OpenXRay xrGame/ui/UITalkWnd and UITalkDialogWnd; the games' talk.xml): what
// has been said between the player and a person above, the player's topics or phrases to pick
// from below, the buttons to trade and to leave. It shows a talk the library runs
// (NoolithData/Game/Dialog.h): each frame it asks the talk for its questions again when they
// changed and adds what was said since. Plain C++, no Unreal.
#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"

#include <cstddef>
#include <functional>
#include <string>
#include <vector>

namespace noolith::game
{
class Talk;
}

namespace noolith::ui
{
class ScrollView;
class Button3t;
class XmlReader;

class TalkWnd : public DialogWnd
{
public:
    NOOLITH_DATA_API TalkWnd();
    NOOLITH_DATA_API ~TalkWnd() override;
    /** Builds it from talk.xml. False if the game has none. */
    NOOLITH_DATA_API bool Init();
    /**
     * The talk to show, with the two names for what is said. breakDisabled: the person's scripts
     * don't let the player leave (no exit by key). trade: the person trades (the trade button shows).
     */
    NOOLITH_DATA_API void SetTalk(game::Talk* inTalk, const std::string& inOurName, const std::string& inOthersName, bool inBreakDisabled, bool trade);
    game::Talk* GetTalk() const { return talk; }
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    /** The questions listed now (the talk's, those with a text). */
    std::size_t QuestionCount() const { return shownQuestions.size(); }
    std::size_t AnswerCount() const { return shownAnswers; }

    /** The player leaves the talk (the exit button, Escape, a phrase that ends it): the host stops it. */
    std::function<void()> onStop;
    /** The trade button. */
    std::function<void()> onTrade;
    /** Something was said: the phrase's text id (its voice file is named after it), and whether the player said it. */
    std::function<void(const std::string& textId, bool actor)> onPhrase;

private:
    struct ShownQuestion
    {
        std::string id, text;
        Button3t* button = nullptr;
    };
    void RebuildQuestions();
    void AddNewAnswers();
    void Ask(std::size_t index);

    game::Talk* talk = nullptr;
    std::string ourName, othersName;
    bool breakDisabled = false;
    XmlReader* xml = nullptr; // the layout, kept for the items made from its templates
    ScrollView* answers = nullptr;
    ScrollView* questions = nullptr;
    Button3t* tradeButton = nullptr;
    Button3t* exitButton = nullptr;
    std::vector<ShownQuestion> shownQuestions;
    std::size_t shownAnswers = 0;
};
} // namespace noolith::ui
