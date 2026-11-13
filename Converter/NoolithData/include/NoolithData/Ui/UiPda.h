#pragma once

// The PDA (OpenXRay xrGame/ui/UIPdaWnd, UITaskWnd, UIMapWnd with UIGlobalMap and UILevelMap,
// UIRankingWnd, UILogsWnd; Call of Pripyat's pda*.xml): its frame, clock and three tabs. The tasks
// tab is the map: the Zone's global map with each level's own map on it (game_maps_single.ltx,
// the levels' level.ltx), where the actor is, panned by dragging and zoomed with the wheel and the
// navigation buttons. The ranking tab shows the actor (name, portrait, money), the logs tab the
// news (none yet). Plain C++, no Unreal.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"

#include <array>
#include <map>
#include <memory>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith::game
{
class Actor;
}

namespace noolith::ui
{
class XmlReader;

/** CUIMapWnd: the global map and the level maps on it, with the actor's spot. */
class MapWnd : public Window
{
public:
    NOOLITH_DATA_API MapWnd();
    NOOLITH_DATA_API ~MapWnd() override;
    /** From pda_tasks.xml's map_wnd; the maps from game.ltx's [global_map], [level_maps_single] and the levels' level.ltx. */
    NOOLITH_DATA_API bool Init(const XmlReader& xml, const std::string& path);
    void SetActor(const game::Actor* a) { actor = a; }

    /** Centres the view on the actor at a zoom showing their level (as the PDA opens). */
    NOOLITH_DATA_API void ViewActor();
    NOOLITH_DATA_API void Zoom(float factor, const Vec2& aroundAbs);
    NOOLITH_DATA_API void Move(float dx, float dy);
    NOOLITH_DATA_API void ResetZoom();

    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;

    /** A location on the map (CMapLocation): an object's place on its level, shown by its type's level-map spot. */
    struct Spot
    {
        std::string type;  // "storyline_task_location": map_spots.xml tells how it looks
        std::string level; // "zaton"
        float x = 0.0f, z = 0.0f;
        std::string hint;
    };
    /** The locations to show (those whose level has a map and whose type has a level-map spot). */
    NOOLITH_DATA_API void SetSpots(std::vector<Spot> list);
    std::size_t SpotCount() const { return spots.size(); }
    struct LevelMap
    {
        std::string name;    // "zaton"
        std::string texture; // "map\map_zaton"
        Rect bound;          // the level's x/z (metres) the texture covers
        Rect global;         // where it sits on the global map (global map units)
    };
    const std::vector<LevelMap>& Levels() const { return levels; }

private:
    void Clamp();
    Rect FrameAbs() const;
    /** A global map point to the screen (UI units). */
    Vec2 ToScreen(float gx, float gy) const;

    const game::Actor* actor = nullptr;
    Window* frame = nullptr;     // level_frame: where the map shows
    std::string globalTexture = "ui\\ui_global_map";
    Rect globalBound{0.0f, 0.0f, 1024.0f, 1024.0f};
    float maxZoom = 6.0f;
    float zoom = 1.0f;           // screen units per global map unit
    Vec2 origin;                 // the global map point at the frame's top left
    std::vector<LevelMap> levels;
    std::string actorTexture = "ui_icons_newPDA_man";
    std::string arrowTexture = "ui_icons_newPDA_manArrow";
    Vec2 actorSize{26.0f, 26.0f}, arrowSize{49.0f, 49.0f};
    float moveStep = 11.0f;
    bool dragging = false;
    Vec2 dragFrom;
    std::array<Window*, 9> navButtons{};
    // A location type's look on the level map (map_spots.xml: <type><level_map spot="..."/>, then that spot).
    struct SpotLook
    {
        std::string texture;
        Vec2 size{19.0f, 19.0f};
        Color color = 0xFFFFFFFFu;
        bool known = false;
    };
    const SpotLook& LookOf(const std::string& type);
    std::vector<Spot> spots;
    std::map<std::string, SpotLook> looks;
    std::unique_ptr<XmlReader> spotsXml; // map_spots.xml, kept for the looks
};

/** CUIPdaWnd with its tabs. */
class PdaWnd : public DialogWnd
{
public:
    NOOLITH_DATA_API PdaWnd();
    NOOLITH_DATA_API ~PdaWnd() override;
    /** Builds it from pda.xml, pda_tasks.xml, pda_ranking.xml and pda_logs.xml. */
    NOOLITH_DATA_API bool Init();
    NOOLITH_DATA_API void SetActor(game::Actor* a);
    /** "eptTasks", "eptRanking", "eptLogs". */
    NOOLITH_DATA_API void SetActiveTab(const std::string& id);
    /** The game's clock (X-Ray's game time, ms since year 1), for the clock and the logs' date. */
    std::uint64_t gameTime = 0;
    /** The keys that close it too (the one that opened it). */
    std::vector<int> closeKeys;

    NOOLITH_DATA_API void Show(bool show) override;
    /** An active task as the task page shows it (CUITaskItem): its title and icon. */
    struct TaskView
    {
        bool has = false;
        std::string title; // a string table id or the text
        std::string icon;
    };
    /** The storyline task and, where the layout has a second item, the additional one. */
    NOOLITH_DATA_API void SetActiveTasks(const TaskView& storyline, const TaskView& secondary);
    /** The layout shows a second task beside the storyline one (the game then keeps two active). */
    bool HasSecondaryTaskItem() const { return secondCaption != nullptr; }
    MapWnd* GetMap() const { return map; }
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;

private:
    game::Actor* actor = nullptr;
    TabControl* tabs = nullptr;
    Static* caption = nullptr;
    Static* clock = nullptr;
    Button3t* closeButton = nullptr;
    Window* taskWnd = nullptr;
    Window* rankingWnd = nullptr;
    Window* logsWnd = nullptr;
    MapWnd* map = nullptr;
    // Tasks
    Static* storyIcon = nullptr;
    Static* storyCaption = nullptr;
    Static* secondIcon = nullptr;
    Static* secondCaption = nullptr;
    // Ranking
    Static* rankName = nullptr;
    Static* rankIcon = nullptr;
    Static* moneyValue = nullptr;
    // Logs
    Static* period = nullptr;
    std::string activeTab;
};
} // namespace noolith::ui
