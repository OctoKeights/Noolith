#include "NoolithData/Ui/UiMessages.h"

#include "NoolithData/Game/News.h"
#include "NoolithData/Ui/UiControls.h"
#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiXml.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cstdio>

namespace noolith::ui
{
MessagesWnd::MessagesWnd() : Window("CUIMessagesWindow") {}
MessagesWnd::~MessagesWnd() = default;

bool MessagesWnd::Init()
{
    if (!HasUI())
        return false;
    XmlReader xml;
    if (!UI().LoadXml(xml, "messages_window.xml") || !xml.NodeExist("sp_log_list"))
        return false;
    SetWndRect(Rect{0.0f, 0.0f, 1024.0f, 768.0f});
    log = new ScrollView("CUIGameLog");
    log->SetAutoDelete(true);
    AttachChild(log);
    XmlInit::InitScrollView(xml, "sp_log_list", 0, log);
    return true;
}

void MessagesWnd::AddNews(const game::GameNews& news)
{
    if (!log || !HasUI())
        return;
    using namespace XmlInit;
    // CUIPdaMsgListItem::InitPdaMsgListItem: the item's parts from maingame_pda_msg.xml.
    XmlReader xml;
    if (!UI().LoadXml(xml, "maingame_pda_msg.xml"))
        return;
    Window* item = new Window("CUIPdaMsgListItem");
    item->SetAutoDelete(true);
    item->SetWndSize(Vec2(log->GetDesiredChildWidth(), 10.0f));
    Static* icon = xml.NodeExist("icon_static") ? CreateStatic(xml, "icon_static", item) : nullptr;
    Static* time = xml.NodeExist("time_static") ? CreateStatic(xml, "time_static", item) : nullptr;
    Static* caption = xml.NodeExist("caption_static") ? CreateStatic(xml, "caption_static", item) : nullptr;
    Static* text = xml.NodeExist("msg_static") ? CreateStatic(xml, "msg_static", item)
                                                : (xml.NodeExist("text_static") ? CreateStatic(xml, "text_static", item) : nullptr);
    if (xml.NodeExist("name_static"))
        CreateStatic(xml, "name_static", item);

    // CUIMessagesWindow::AddIconedPdaMessage
    if (time)
    {
        char clock[16];
        std::snprintf(clock, sizeof(clock), "%02u:%02u", static_cast<unsigned>((news.receiveTime / 3600000ull) % 24ull),
            static_cast<unsigned>((news.receiveTime / 60000ull) % 60ull));
        time->SetText(clock);
        // The caption starts right after the time, however wide that is.
        time->AdjustWidthToText();
        if (caption)
            caption->SetWndPos(Vec2(time->GetWndPos().x + time->GetWidth() + 3.0f, caption->GetWndPos().y));
    }
    if (caption)
        caption->SetTextST(news.caption);
    if (text)
        text->SetTextST(news.text);
    const float* r = news.textureRect;
    const bool ownRect = r[2] - r[0] != 0.0f || r[3] - r[1] != 0.0f;
    if (icon)
    {
        if (!news.texture.empty())
            icon->InitTexture(news.texture);
        // The layout's stretch holds for whatever icon the news brings.
        icon->SetStretchTexture(xml.ReadAttribInt("icon_static", 0, "stretch", 0) != 0);
        if (ownRect)
        {
            icon->SetTextureRect(Rect{r[0], r[1], r[2], r[3]});
            if (text)
                text->SetWndPos(Vec2(icon->GetWidth(), text->GetWndPos().y));
        }
    }
    float height = icon ? icon->GetHeight() : 0.0f;
    if (text)
    {
        text->AdjustHeightToText();
        height = std::max(height, text->GetWndPos().y + text->GetHeight());
    }
    item->SetHeight(height + 3.0f);
    log->AddWindow(item, true);
    log->ScrollToEnd();
    shown.push_back(Shown{item, UI().timeMs + static_cast<std::uint32_t>(std::max(news.showTime, 0))});
}

void MessagesWnd::Update()
{
    Window::Update();
    if (!log || !HasUI())
        return;
    // CUIGameLog::Update: a message whose time has run out leaves the list. (X-Ray fades it out
    // over that time with the ui_main_msgs_short colour animation; here it is shown, then gone.)
    const std::uint32_t now = UI().timeMs;
    for (auto it = shown.begin(); it != shown.end();)
    {
        if (now < it->endTime)
        {
            ++it;
            continue;
        }
        log->RemoveWindow(it->item);
        it = shown.erase(it);
    }
}
} // namespace noolith::ui
