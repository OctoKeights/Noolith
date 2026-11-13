#pragma once
// The HUD's message list (OpenXRay xrGame/ui/UIMessagesWindow's single-player game log with
// UIPdaMsgListItem; messages_window.xml and maingame_pda_msg.xml): the news the actor receives,
// each with its icon, the time it came, its caption and text, shown for its time. Plain C++, no
// Unreal.
#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiWindow.h"

#include <cstddef>
#include <cstdint>
#include <vector>

namespace noolith::game
{
struct GameNews;
}

namespace noolith::ui
{
class ScrollView;

class MessagesWnd : public Window
{
public:
    NOOLITH_DATA_API MessagesWnd();
    NOOLITH_DATA_API ~MessagesWnd() override;
    /** Builds the list from messages_window.xml. False if the game has none. */
    NOOLITH_DATA_API bool Init();
    /** CUIMessagesWindow::AddIconedPdaMessage: the news joins the list for its show time. */
    NOOLITH_DATA_API void AddNews(const game::GameNews& news);
    /** The messages whose time is over go. */
    NOOLITH_DATA_API void Update() override;
    std::size_t Count() const { return shown.size(); }

private:
    struct Shown
    {
        Window* item = nullptr;
        std::uint32_t endTime = 0; // the UI's clock, ms
    };
    ScrollView* log = nullptr;
    std::vector<Shown> shown;
};
} // namespace noolith::ui
