#include "NoolithData/Ui/UiTalk.h"

#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Ui/UiControls.h"
#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiXml.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cstdio>

namespace noolith::ui
{
namespace
{
constexpr int kDikEscape = 1; // DIK_ESCAPE
constexpr int kDik1 = 2;      // DIK_1 ... DIK_0 = 11

std::string TalkTranslate(const std::string& id)
{
    return HasUI() ? UI().strings.Translate(id) : id;
}

float TalkAttribute(const XmlReader& xml, const std::string& path, const char* name, float fallback)
{
    const XmlNode* node = xml.NavigateToNode(path, 0);
    return node ? xml.ReadAttribFlt(node, name, fallback) : fallback;
}
} // namespace

TalkWnd::TalkWnd() : DialogWnd("CUITalkWnd") {}

TalkWnd::~TalkWnd()
{
    delete xml;
}

bool TalkWnd::Init()
{
    if (!HasUI())
        return false;
    using namespace XmlInit;
    delete xml;
    xml = new XmlReader();
    if (!UI().LoadXml(*xml, "talk.xml"))
    {
        delete xml;
        xml = nullptr;
        return false;
    }
    InitWindow(*xml, "main", 0, this, false);
    for (const char* background : {"top_background", "bottom_background", "right_character_icon", "left_character_icon"})
        if (xml->NodeExist(background))
            CreateStatic(*xml, background, this);

    // Call of Pripyat and Clear Sky: frame_bottom (the player's phrases) and frame_top (the talk);
    // Shadow of Chernobyl: two frame lines, the talk's first.
    Window* top = xml->NodeExist("frame_top") ? static_cast<Window*>(CreateStatic(*xml, "frame_top", this)) : nullptr;
    Window* bottom = xml->NodeExist("frame_bottom") ? static_cast<Window*>(CreateStatic(*xml, "frame_bottom", this)) : nullptr;
    if (!top && xml->NodeExist("frame_line_window", 0))
    {
        FrameLine* line = new FrameLine();
        line->SetAutoDelete(true);
        AttachChild(line);
        InitFrameLine(*xml, "frame_line_window", 0, line);
        top = line;
    }
    if (!bottom && xml->NodeExist("frame_line_window", 1))
    {
        FrameLine* line = new FrameLine();
        line->SetAutoDelete(true);
        AttachChild(line);
        InitFrameLine(*xml, "frame_line_window", 1, line);
        bottom = line;
    }
    answers = CreateScrollView(*xml, "answers_list", top ? top : this);
    questions = CreateScrollView(*xml, "questions_list", bottom ? bottom : this);
    if (xml->NodeExist("button"))
        tradeButton = Create3tButton(*xml, "button", this);
    if (xml->NodeExist("button_exit"))
        exitButton = Create3tButton(*xml, "button_exit", this);
    for (Button3t* button : {tradeButton, exitButton})
        if (button)
            button->SetMessageTarget(this);
    return answers && questions;
}

void TalkWnd::SetTalk(game::Talk* inTalk, const std::string& inOurName, const std::string& inOthersName, bool inBreakDisabled, bool trade)
{
    talk = inTalk;
    if (!talk)
        return; // what's listed stays until the next talk: a click on it may be what ended this one
    ourName = inOurName;
    othersName = inOthersName;
    breakDisabled = inBreakDisabled;
    shownAnswers = 0;
    shownQuestions.clear();
    if (answers)
        answers->Clear();
    if (questions)
        questions->Clear();
    if (tradeButton)
        tradeButton->Show(trade);
    if (exitButton)
        exitButton->Show(!breakDisabled);
    AddNewAnswers();
    RebuildQuestions();
}

void TalkWnd::AddNewAnswers()
{
    // CUITalkDialogWnd::AddAnswer / AddIconedAnswer
    if (!talk || !answers || !xml)
        return;
    using namespace XmlInit;
    const std::vector<game::Talk::Answer>& said = talk->Answers();
    if (said.size() < shownAnswers)
        shownAnswers = 0; // another talk began
    bool added = false;
    for (; shownAnswers < said.size(); ++shownAnswers)
    {
        const game::Talk::Answer& answer = said[shownAnswers];
        std::string path = answer.iconed ? answer.templateName : (answer.actor ? "actor_answer_item" : "other_answer_item");
        if (!xml->NodeExist(path))
            path = answer.actor ? "actor_answer_item" : "other_answer_item";
        if (!xml->NodeExist(path))
            continue;
        Window* item = new Window("CUIAnswerItem");
        item->SetAutoDelete(true);
        InitWindow(*xml, path, 0, item);
        const float minHeight = TalkAttribute(*xml, path, "min_height", 15.0f);
        const float footer = TalkAttribute(*xml, path, "bottom_footer", 0.0f);
        Static* text = CreateStatic(*xml, path + ":content_text", item);
        Static* name = xml->NodeExist(path + ":name_caption") ? CreateStatic(*xml, path + ":name_caption", item) : nullptr;
        if (answer.iconed)
        {
            // The caption above the text, the item's or the money's icon beside it.
            const std::string words = answer.caption.empty()
                                          ? TalkTranslate(answer.text)
                                          : TalkTranslate(answer.caption) + "\\n %c[250,255,232,208]" + TalkTranslate(answer.text);
            if (text)
                text->SetText(words);
            if (name)
                name->SetText("");
            if (xml->NodeExist(path + ":msg_icon") && !answer.texture.empty())
                if (Static* icon = CreateStatic(*xml, path + ":msg_icon", item))
                {
                    icon->InitTexture(answer.texture);
                    const float* r = answer.textureRect;
                    if (r[2] - r[0] != 0.0f || r[3] - r[1] != 0.0f)
                        icon->SetTextureRect(Rect{r[0], r[1], r[2], r[3]});
                    icon->SetStretchTexture(true);
                }
        }
        else
        {
            if (name)
                name->SetText(answer.actor ? ourName : othersName);
            if (text)
                text->SetText(TalkTranslate(answer.text));
            if (onPhrase)
                onPhrase(answer.text, answer.actor);
        }
        float height = minHeight;
        if (text)
        {
            text->AdjustHeightToText();
            height = std::max(minHeight, text->GetWndPos().y + text->GetHeight());
        }
        item->SetHeight(height + footer);
        answers->AddWindow(item, true);
        added = true;
    }
    if (added)
        answers->ScrollToEnd();
}

void TalkWnd::RebuildQuestions()
{
    // CUITalkWnd::UpdateQuestions' listing, CUITalkDialogWnd::AddQuestion
    if (!talk || !questions || !xml)
        return;
    using namespace XmlInit;
    const std::vector<game::Talk::Question>& asked = talk->Questions();
    bool same = asked.size() == shownQuestions.size();
    for (std::size_t i = 0; same && i < asked.size(); ++i)
        same = asked[i].id == shownQuestions[i].id && asked[i].text == shownQuestions[i].text;
    if (same)
        return;
    questions->Clear();
    shownQuestions.clear();
    const std::string path = "question_item";
    if (!xml->NodeExist(path))
        return;
    const float minHeight = TalkAttribute(*xml, path, "min_height", 15.0f);
    for (const game::Talk::Question& question : asked)
    {
        Window* item = new Window("CUIQuestionItem");
        item->SetAutoDelete(true);
        InitWindow(*xml, path, 0, item);
        Button3t* text = Create3tButton(*xml, path + ":content_text", item);
        Static* number = xml->NodeExist(path + ":num_text") ? CreateStatic(*xml, path + ":num_text", item) : nullptr;
        const std::size_t place = shownQuestions.size() + 1;
        if (number && place <= 10)
        {
            char buffer[16];
            std::snprintf(buffer, sizeof(buffer), "%d.", place == 10 ? 0 : static_cast<int>(place));
            number->SetText(buffer);
        }
        float height = minHeight;
        if (text)
        {
            text->SetText(TalkTranslate(question.text));
            text->AdjustHeightToText();
            text->SetMessageTarget(this);
            height = std::max(minHeight, text->GetWndPos().y + text->GetHeight());
        }
        item->SetHeight(height);
        questions->AddWindow(item, true);
        shownQuestions.push_back(ShownQuestion{question.id, question.text, text});
    }
}

void TalkWnd::Ask(std::size_t index)
{
    if (!talk || index >= shownQuestions.size())
        return;
    const std::string id = shownQuestions[index].id; // a copy: asking rebuilds the list
    talk->Ask(id);
}

void TalkWnd::Update()
{
    DialogWnd::Update();
    if (!talk)
        return;
    if (!talk->Active())
    {
        // A phrase's action ended it (or the scripts did): the window goes with it.
        if (onStop)
            onStop();
        return;
    }
    talk->Update();
    AddNewAnswers();
    RebuildQuestions();
}

void TalkWnd::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == BUTTON_CLICKED)
    {
        if (sender == exitButton && exitButton)
        {
            if (onStop)
                onStop();
            return;
        }
        if (sender == tradeButton && tradeButton)
        {
            if (onTrade)
                onTrade();
            return;
        }
        for (std::size_t i = 0; i < shownQuestions.size(); ++i)
            if (shownQuestions[i].button == sender)
            {
                Ask(i);
                return;
            }
    }
    DialogWnd::SendMessage(sender, msg, data);
}

bool TalkWnd::OnKeyboardAction(int dik, int keyboardAction)
{
    if (keyboardAction == WINDOW_KEY_PRESSED)
    {
        // 1..9 and 0 pick the question at that place.
        if (dik >= kDik1 && dik < kDik1 + 10)
        {
            Ask(static_cast<std::size_t>(dik - kDik1));
            return true;
        }
        if (dik == kDikEscape)
        {
            if (!breakDisabled && onStop)
                onStop();
            return true;
        }
    }
    return Window::OnKeyboardAction(dik, keyboardAction);
}
} // namespace noolith::ui
