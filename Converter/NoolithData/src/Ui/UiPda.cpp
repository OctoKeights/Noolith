#include "NoolithData/Ui/UiPda.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>

namespace noolith::ui
{
namespace
{
std::string Translate(const std::string& id) { return HasUI() ? UI().strings.Translate(id) : id; }

/** A page's background: a frame (CUIFrameWindow) when its texture has the nine pieces, else a static. */
Window* CreateBackground(const XmlReader& xml, const std::string& path, Window* parent)
{
    const std::string texture = xml.Read(path + ":texture", 0, "");
    if (!texture.empty() && HasUI() && UI().textures.Find(texture + "_back"))
        return XmlInit::CreateFrameWindow(xml, path, parent);
    return XmlInit::CreateStatic(xml, path, parent);
}

Rect ParseRect(const std::string& s, const Rect& def)
{
    // Four numbers with anything that isn't part of a number between them ("0, 0, 1024, 768").
    float v[4];
    const char* p = s.c_str();
    for (int i = 0; i < 4; ++i)
    {
        if (i > 0)
        {
            const char* separator = p;
            while (*p && !std::strchr("0123456789.-", *p))
                ++p;
            if (p == separator)
                return def;
        }
        char* end = nullptr;
        v[i] = std::strtof(p, &end);
        if (end == p)
            return def;
        p = end;
    }
    return Rect(v[0], v[1], v[2], v[3]);
}

// date_time.cpp's split_time: the game's clock in ms since 1 January of year 1.
void SplitTime(std::uint64_t t, int& year, int& month, int& day, int& hour, int& minute)
{
    const std::uint64_t msPerDay = 24ull * 3600ull * 1000ull;
    std::uint64_t days = t / msPerDay;
    const std::uint64_t rest = t % msPerDay;
    hour = static_cast<int>(rest / 3600000ull);
    minute = static_cast<int>((rest / 60000ull) % 60ull);
    // Days to a Gregorian date (from 1 January of year 1).
    year = 1;
    auto leap = [](int y) { return (y % 4 == 0 && y % 100 != 0) || y % 400 == 0; };
    while (true)
    {
        const std::uint64_t len = leap(year) ? 366 : 365;
        if (days < len)
            break;
        days -= len;
        ++year;
    }
    static const int kMonth[] = {31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};
    month = 1;
    for (int m = 0; m < 12; ++m)
    {
        const int len = kMonth[m] + (m == 1 && leap(year) ? 1 : 0);
        if (days < static_cast<std::uint64_t>(len))
            break;
        days -= static_cast<std::uint64_t>(len);
        ++month;
    }
    day = static_cast<int>(days) + 1;
}
} // namespace

// --- MapWnd ------------------------------------------------------------------------------------

MapWnd::MapWnd() : Window("CUIMapWnd") {}
MapWnd::~MapWnd() = default;

bool MapWnd::Init(const XmlReader& xml, const std::string& path)
{
    using namespace XmlInit;
    const XmlNode* node = xml.NavigateToNode(path);
    if (!node || !HasUI())
        return false;
    moveStep = xml.ReadAttribFlt(node, "map_move_step", 11.0f);
    {
        XmlScope scope(xml, node);
        InitWindow(xml, "main_wnd", 0, this);
        // The frame's background (main_wnd's own auto statics) draws under the map.
        frame = CreateWindow(xml, "level_frame", this);
        if (Window* mapFrame = CreateWindow(xml, "main_map_frame", this))
            mapFrame->SetCustomDraw(true); // over the map
    }

    // The maps: game.ltx's [global_map] and [level_maps_single], each level's level.ltx [level_map].
    const FileSystem& fs = UI().fs;
    const Ini game("configs/game.ltx", fs.read, fs.list);
    if (const std::string* t = game.ReadString("global_map", "texture"))
        globalTexture = *t;
    if (const std::string* b = game.ReadString("global_map", "bound_rect"))
        globalBound = ParseRect(*b, globalBound);
    if (const std::string* z = game.ReadString("global_map", "max_zoom"))
        maxZoom = static_cast<float>(std::atof(z->c_str()));
    if (const Ini::Section* s = game.FindSection("level_maps_single"))
        for (const Ini::Item& line : s->data)
        {
            LevelMap level;
            level.name = line.name;
            const std::string* g = game.ReadString(level.name, "global_rect");
            if (!g)
                continue;
            level.global = ParseRect(*g, Rect());
            const Ini levelLtx("levels/" + level.name + "/level.ltx", fs.read, fs.list);
            const std::string* texture = levelLtx.ReadString("level_map", "texture");
            const std::string* bound = levelLtx.ReadString("level_map", "bound_rect");
            if (!texture || !bound)
                continue;
            level.texture = *texture;
            level.bound = ParseRect(*bound, Rect());
            levels.push_back(level);
        }

    // map_spots.xml: the actor's spots (the other locations' looks are read from it as they come).
    spotsXml = std::make_unique<XmlReader>();
    XmlReader& spotsFile = *spotsXml;
    if (!UI().LoadXml(spotsFile, "map_spots.xml"))
        spotsXml.reset();
    else
    {
        if (const XmlNode* s = spotsFile.NavigateToNode("actor_level_spot"))
        {
            actorSize = Vec2(spotsFile.ReadAttribFlt(s, "width", 26.0f), spotsFile.ReadAttribFlt(s, "height", 26.0f));
            actorTexture = spotsFile.Read("actor_level_spot:texture", 0, actorTexture);
        }
        if (const XmlNode* s = spotsFile.NavigateToNode("actor_level_spot_p"))
        {
            arrowSize = Vec2(spotsFile.ReadAttribFlt(s, "width", 49.0f), spotsFile.ReadAttribFlt(s, "height", 49.0f));
            arrowTexture = spotsFile.Read("actor_level_spot_p:texture", 0, arrowTexture);
        }
    }
    ResetZoom();
    return true;
}

Rect MapWnd::FrameAbs() const { return frame ? frame->GetAbsoluteRect() : GetAbsoluteRect(); }

Vec2 MapWnd::ToScreen(float gx, float gy) const
{
    const Rect f = FrameAbs();
    return Vec2(f.x1 + (gx - origin.x) * zoom, f.y1 + (gy - origin.y) * zoom);
}

void MapWnd::Clamp()
{
    const Rect f = FrameAbs();
    // CUIGlobalMap: never smaller than the frame.
    const float minZoom = std::max(f.Width() / std::max(1.0f, globalBound.Width()), f.Height() / std::max(1.0f, globalBound.Height()));
    zoom = std::clamp(zoom, minZoom, std::max(minZoom, maxZoom));
    const float viewW = f.Width() / zoom, viewH = f.Height() / zoom;
    origin.x = std::clamp(origin.x, globalBound.x1, std::max(globalBound.x1, globalBound.x2 - viewW));
    origin.y = std::clamp(origin.y, globalBound.y1, std::max(globalBound.y1, globalBound.y2 - viewH));
}

void MapWnd::ResetZoom()
{
    zoom = 0.0f; // the smallest
    origin = Vec2(globalBound.x1, globalBound.y1);
    Clamp();
}

void MapWnd::ViewActor()
{
    const Rect f = FrameAbs();
    const LevelMap* level = nullptr;
    for (const LevelMap& l : levels)
        if (actor && l.name == actor->level)
            level = &l;
    if (!level)
    {
        ResetZoom();
        return;
    }
    // The level's map fills the frame's height; the actor in the middle.
    zoom = f.Height() / std::max(1.0f, level->global.Height());
    float gx = (level->global.x1 + level->global.x2) / 2.0f, gy = (level->global.y1 + level->global.y2) / 2.0f;
    if (actor)
    {
        const float u = (actor->position[0] - level->bound.x1) / std::max(0.001f, level->bound.Width());
        const float v = (level->bound.y2 - actor->position[2]) / std::max(0.001f, level->bound.Height());
        gx = level->global.x1 + u * level->global.Width();
        gy = level->global.y1 + v * level->global.Height();
    }
    Clamp();
    origin = Vec2(gx - f.Width() / zoom / 2.0f, gy - f.Height() / zoom / 2.0f);
    Clamp();
}

void MapWnd::Zoom(float factor, const Vec2& aroundAbs)
{
    const Rect f = FrameAbs();
    const float gx = origin.x + (aroundAbs.x - f.x1) / zoom, gy = origin.y + (aroundAbs.y - f.y1) / zoom;
    zoom *= factor;
    Clamp();
    origin = Vec2(gx - (aroundAbs.x - f.x1) / zoom, gy - (aroundAbs.y - f.y1) / zoom);
    Clamp();
}

void MapWnd::Move(float dx, float dy)
{
    origin.x -= dx / zoom;
    origin.y -= dy / zoom;
    Clamp();
}

void MapWnd::Draw()
{
    if (!HasUI())
        return;
    // main_wnd's background, the map clipped to the level frame, then the frame over it.
    for (Window* c : children)
        if (c->IsShown() && !c->GetCustomDraw() && c != frame)
            c->Draw();
    const Rect f = FrameAbs();
    UI().PushScissor(f);
    auto quad = [&](const std::string& texture, const Rect& screen, Color color = kWhite, float angle = 0.0f) {
        DrawQuad q;
        q.texture = texture;
        if (const TextureInfo* t = UI().textures.Find(texture))
        {
            q.texture = t->file;
            q.texels = t->rect;
        }
        else
            q.texels = Rect(0.0f, 0.0f, -1.0f, -1.0f);
        q.screen = screen;
        q.color = color;
        q.angle = angle;
        UI().AddQuad(std::move(q));
    };
    const Vec2 g1 = ToScreen(globalBound.x1, globalBound.y1), g2 = ToScreen(globalBound.x2, globalBound.y2);
    quad(globalTexture, Rect(g1.x, g1.y, g2.x, g2.y));
    for (const LevelMap& l : levels)
    {
        const Vec2 a = ToScreen(l.global.x1, l.global.y1), b = ToScreen(l.global.x2, l.global.y2);
        quad(l.texture, Rect(a.x, a.y, b.x, b.y));
    }
    // The map's locations (CMapLocation::UpdateSpot on the level map), each by its type's spot.
    for (const Spot& spot : spots)
    {
        const SpotLook& look = LookOf(spot.type);
        if (!look.known)
            continue;
        for (const LevelMap& l : levels)
            if (l.name == spot.level)
            {
                const float u = (spot.x - l.bound.x1) / std::max(0.001f, l.bound.Width());
                const float v = (l.bound.y2 - spot.z) / std::max(0.001f, l.bound.Height());
                const Vec2 p = ToScreen(l.global.x1 + u * l.global.Width(), l.global.y1 + v * l.global.Height());
                quad(look.texture, Rect(p.x - look.size.x / 2, p.y - look.size.y / 2, p.x + look.size.x / 2, p.y + look.size.y / 2), look.color);
                break;
            }
    }
    // The actor where they are on their level (CUICustomMap::ConvertRealToLocal: x right, z up).
    if (actor)
        for (const LevelMap& l : levels)
            if (l.name == actor->level)
            {
                const float u = (actor->position[0] - l.bound.x1) / std::max(0.001f, l.bound.Width());
                const float v = (l.bound.y2 - actor->position[2]) / std::max(0.001f, l.bound.Height());
                const Vec2 p = ToScreen(l.global.x1 + u * l.global.Width(), l.global.y1 + v * l.global.Height());
                quad(arrowTexture, Rect(p.x - arrowSize.x / 2, p.y - arrowSize.y / 2, p.x + arrowSize.x / 2, p.y + arrowSize.y / 2), kWhite, actor->heading);
                quad(actorTexture, Rect(p.x - actorSize.x / 2, p.y - actorSize.y / 2, p.x + actorSize.x / 2, p.y + actorSize.y / 2));
            }
    UI().PopScissor();
    for (Window* c : children)
        if (c->IsShown() && c->GetCustomDraw())
            c->Draw();
}

void MapWnd::SetSpots(std::vector<Spot> list)
{
    spots = std::move(list);
}

const MapWnd::SpotLook& MapWnd::LookOf(const std::string& type)
{
    const auto found = looks.find(type);
    if (found != looks.end())
        return found->second;
    SpotLook look;
    if (spotsXml && !type.empty())
    {
        // CMapLocation::LoadSpot: the type's level_map names the spot to draw.
        const std::string spotName = spotsXml->ReadAttrib(type + ":level_map", 0, "spot", "");
        const XmlNode* spot = spotName.empty() ? nullptr : spotsXml->NavigateToNode(spotName);
        if (spot)
        {
            look.size = Vec2(spotsXml->ReadAttribFlt(spot, "width", 19.0f), spotsXml->ReadAttribFlt(spot, "height", 19.0f));
            look.texture = spotsXml->Read(spotName + ":texture", 0, "");
            if (const XmlNode* texture = spotsXml->NavigateToNode(spotName + ":texture"))
            {
                const int r = spotsXml->ReadAttribInt(texture, "r", 255), g = spotsXml->ReadAttribInt(texture, "g", 255),
                          b = spotsXml->ReadAttribInt(texture, "b", 255), a = spotsXml->ReadAttribInt(texture, "a", 255);
                look.color = (static_cast<Color>(a & 255) << 24) | (static_cast<Color>(r & 255) << 16) | (static_cast<Color>(g & 255) << 8) |
                             static_cast<Color>(b & 255);
            }
            look.known = !look.texture.empty();
        }
    }
    return looks.emplace(type, look).first->second;
}

void PdaWnd::SetActiveTasks(const TaskView& storyline, const TaskView& secondary)
{
    // CUITaskItem::InitTask: the task's title and icon, or the "no active task" line.
    const auto show = [](Static* title, Static* icon, const TaskView& task) {
        if (title)
            title->SetText(Translate(task.has ? task.title : std::string("st_no_active_task")));
        if (icon)
        {
            icon->Show(task.has && !task.icon.empty());
            if (task.has && !task.icon.empty())
            {
                icon->InitTexture(task.icon);
                icon->SetStretchTexture(true); // CUITaskItem::InitTask
            }
        }
    };
    show(storyCaption, storyIcon, storyline);
    show(secondCaption, secondIcon, secondary);
}

bool MapWnd::OnMouseAction(float x, float y, int mouseAction)
{
    const Rect f = FrameAbs();
    const Vec2 cursor = HasUI() ? UI().cursor : Vec2();
    switch (mouseAction)
    {
    case WINDOW_LBUTTON_DOWN:
    case WINDOW_LBUTTON_DB_CLICK:
        if (Window::OnMouseAction(x, y, mouseAction))
            return true; // a button
        if (f.In(cursor))
        {
            dragging = true;
            dragFrom = cursor;
            return true;
        }
        break;
    case WINDOW_LBUTTON_UP:
        if (dragging)
        {
            dragging = false;
            return true;
        }
        break;
    case WINDOW_MOUSE_MOVE:
        if (dragging && HasUI() && UI().mouseDown[0])
        {
            Move(cursor.x - dragFrom.x, cursor.y - dragFrom.y);
            dragFrom = cursor;
            return true;
        }
        dragging = false;
        break;
    case WINDOW_MOUSE_WHEEL_UP:
    case WINDOW_MOUSE_WHEEL_DOWN:
        if (f.In(cursor))
        {
            Zoom(mouseAction == WINDOW_MOUSE_WHEEL_UP ? 1.25f : 0.8f, cursor);
            return true;
        }
        break;
    default: break;
    }
    return Window::OnMouseAction(x, y, mouseAction);
}

void MapWnd::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == BUTTON_CLICKED || msg == BUTTON_DOWN)
    {
        const Rect f = FrameAbs();
        const Vec2 centre((f.x1 + f.x2) / 2.0f, (f.y1 + f.y2) / 2.0f);
        const float step = moveStep * 10.0f;
        const std::string& n = sender ? sender->WindowName() : std::string();
        if (msg == BUTTON_CLICKED)
        {
            if (n == "btn_nav_up")
                Move(0.0f, step);
            else if (n == "btn_nav_down")
                Move(0.0f, -step);
            else if (n == "btn_nav_left")
                Move(step, 0.0f);
            else if (n == "btn_nav_right")
                Move(-step, 0.0f);
            else if (n == "btn_nav_zoom_in")
                Zoom(1.5f, centre);
            else if (n == "btn_nav_zoom_out")
                Zoom(1.0f / 1.5f, centre);
            else if (n == "btn_nav_center" || n == "btn_task_focus")
                ViewActor();
            else if (n == "btn_nav_zmreset" || n == "btn_nav_reset")
                ResetZoom();
            else
            {
                Window::SendMessage(sender, msg, data);
                return;
            }
            return;
        }
    }
    Window::SendMessage(sender, msg, data);
}

// --- PdaWnd ------------------------------------------------------------------------------------

PdaWnd::PdaWnd() : DialogWnd("CUIPdaWnd") {}
PdaWnd::~PdaWnd() = default;

bool PdaWnd::Init()
{
    if (!HasUI())
        return false;
    using namespace XmlInit;
    XmlReader xml;
    if (!UI().LoadXml(xml, "pda.xml"))
        return false;
    InitWindow(xml, "main", 0, this);
    CreateStatic(xml, "background_static", this);

    // The tabs' pages, under the frame's top (they're drawn in the PDA's screen).
    {
        XmlReader tasks;
        if (UI().LoadXml(tasks, "pda_tasks.xml"))
        {
            taskWnd = CreateWindow(tasks, "main_wnd", this);
            if (taskWnd)
            {
                for (const char* s : {"background", "center_background"})
                    CreateBackground(tasks, s, taskWnd);
                if (Window* line = CreateWindow(tasks, "line_devider", taskWnd))
                    (void)line;
                map = new MapWnd();
                map->SetAutoDelete(true);
                taskWnd->AttachChild(map);
                map->Init(tasks, "map_wnd");
                for (const char* f : {"filter_treasures", "filter_primary_objects", "filter_secondary_tasks", "filter_quest_npcs"})
                    if (CheckButton* c = CreateCheck(tasks, f, taskWnd))
                        c->SetCheck(true);
                if (Window* task = CreateWindow(tasks, "storyline_task_item", taskWnd))
                {
                    XmlScope scope(tasks, tasks.NavigateToNode("storyline_task_item"));
                    storyIcon = CreateStatic(tasks, "t_icon", task);
                    storyCaption = CreateStatic(tasks, "t_caption", task);
                    if (storyCaption)
                        storyCaption->SetText(Translate("st_no_active_task"));
                }
                if (tasks.NodeExist("secondary_task_item"))
                    if (Window* task = CreateWindow(tasks, "secondary_task_item", taskWnd))
                    {
                        XmlScope scope(tasks, tasks.NavigateToNode("secondary_task_item"));
                        secondIcon = CreateStatic(tasks, "t_icon", task);
                        secondCaption = CreateStatic(tasks, "t_caption", task);
                        if (secondCaption)
                            secondCaption->SetText(Translate("st_no_active_task"));
                    }
                if (Button3t* focus = Create3tButton(tasks, "btn_task_focus", taskWnd))
                    focus->SetMessageTarget(map);
                if (Window* nav = CreateWindow(tasks, "btn_nav_parent", taskWnd))
                {
                    XmlScope scope(tasks, tasks.NavigateToNode("btn_nav_parent"));
                    for (int i = 0; i < 9; ++i)
                        if (Button3t* b = Create3tButton(tasks, "btn_nav_" + std::to_string(i), nav))
                            b->SetMessageTarget(map);
                }
            }
        }
        XmlReader ranking;
        if (UI().LoadXml(ranking, "pda_ranking.xml"))
        {
            rankingWnd = CreateWindow(ranking, "main_wnd", this);
            if (rankingWnd)
            {
                CreateBackground(ranking, "background", rankingWnd);
                CreateBackground(ranking, "down_background", rankingWnd);
                if (Window* info = CreateWindow(ranking, "actor_ch_info", rankingWnd))
                {
                    XmlScope scope(ranking, ranking.NavigateToNode("actor_ch_info"));
                    rankIcon = CreateStatic(ranking, "icon", info);
                    rankName = CreateStatic(ranking, "name_static", info);
                    if (rankIcon)
                        rankIcon->SetStretchTexture(true);
                }
                for (const char* s : {"actor_icon_over", "money_caption", "center_caption", "monster_background", "monster_icon_back",
                         "monster_over", "favorite_weapon_ramka", "favorite_weapon_back", "favorite_weapon_over", "achievements_background"})
                    CreateBackground(ranking, s, rankingWnd);
                moneyValue = CreateStatic(ranking, "money_value", rankingWnd);
            }
        }
        XmlReader logs;
        if (UI().LoadXml(logs, "pda_logs.xml"))
        {
            logsWnd = CreateWindow(logs, "main_wnd", this);
            if (logsWnd)
            {
                for (const char* s : {"background", "center_background"})
                    CreateBackground(logs, s, logsWnd);
                for (const char* s : {"center_caption", "period_caption"})
                    CreateStatic(logs, s, logsWnd);
                period = CreateStatic(logs, "period", logsWnd);
                for (const char* f : {"filter_news", "filter_talk"})
                    if (CheckButton* c = CreateCheck(logs, f, logsWnd))
                        c->SetCheck(true);
                for (const char* b : {"btn_prev_period", "btn_next_period"})
                    Create3tButton(logs, b, logsWnd);
            }
        }
    }

    // Over the pages: the noise, caption, clock, close button and the tabs.
    CreateStatic(xml, "noice_static", this);
    caption = CreateStatic(xml, "caption_static", this);
    clock = CreateStatic(xml, "clock_wnd", this);
    closeButton = Create3tButton(xml, "close_button", this);
    tabs = new TabControl();
    tabs->SetAutoDelete(true);
    AttachChild(tabs);
    InitTabControl(xml, "tab", 0, tabs);
    tabs->SetMessageTarget(this);
    SetActiveTab("eptTasks");
    return true;
}

void PdaWnd::SetActor(game::Actor* a)
{
    actor = a;
    if (map)
        map->SetActor(a);
}

void PdaWnd::SetActiveTab(const std::string& id)
{
    activeTab = id;
    if (tabs && tabs->GetActiveId() != id)
        tabs->SetActiveTab(id);
    if (taskWnd)
        taskWnd->Show(id == "eptTasks");
    if (rankingWnd)
        rankingWnd->Show(id == "eptRanking");
    if (logsWnd)
        logsWnd->Show(id == "eptLogs");
    if (caption)
    {
        const char* key = id == "eptRanking" ? "pda_btn_ranking" : id == "eptLogs" ? "pda_btn_logs" : "pda_btn_quests";
        caption->SetText(Translate(key));
    }
}

void PdaWnd::Show(bool show)
{
    if (show && !IsShown() && map && activeTab == "eptTasks")
    {
        DialogWnd::Show(show);
        map->ViewActor();
        if (HasUI() && UI().playSound)
            UI().playSound("interface\\pda\\pda_on");
        return;
    }
    if (!show && IsShown() && HasUI() && UI().playSound)
        UI().playSound("interface\\pda\\pda_off");
    DialogWnd::Show(show);
}

void PdaWnd::Update()
{
    int year = 0, month = 0, day = 0, hour = 0, minute = 0;
    SplitTime(gameTime, year, month, day, hour, minute);
    char buf[64];
    if (clock)
    {
        std::snprintf(buf, sizeof(buf), "%02d:%02d", hour, minute);
        clock->SetText(buf);
    }
    if (period)
    {
        std::snprintf(buf, sizeof(buf), "%02d.%02d.%04d", day, month, year);
        period->SetText(buf);
    }
    if (actor)
    {
        if (rankName)
            rankName->SetText(Translate(actor->name));
        if (rankIcon && rankIcon->GetStaticItem().Texture() != actor->icon && !actor->icon.empty())
        {
            rankIcon->InitTexture(actor->icon);
            rankIcon->SetStretchTexture(true);
        }
        if (moneyValue)
            moneyValue->SetText(std::to_string(actor->money) + " " + (HasUI() && UI().strings.Has("st_currency") ? Translate("st_currency") : std::string("RU")));
    }
    DialogWnd::Update();
}

bool PdaWnd::OnKeyboardAction(int dik, int keyboardAction)
{
    if (keyboardAction == WINDOW_KEY_PRESSED &&
        (dik == KeyCodeFromName("kESCAPE") || std::find(closeKeys.begin(), closeKeys.end(), dik) != closeKeys.end()))
    {
        HideDialog();
        return true;
    }
    return DialogWnd::OnKeyboardAction(dik, keyboardAction);
}

void PdaWnd::SendMessage(Window* sender, int msg, void* data)
{
    if (sender == closeButton && msg == BUTTON_CLICKED)
    {
        HideDialog();
        return;
    }
    if (sender == tabs && msg == TAB_CHANGED)
    {
        SetActiveTab(tabs->GetActiveId());
        if (activeTab == "eptTasks" && map)
            map->ViewActor();
        return;
    }
    DialogWnd::SendMessage(sender, msg, data);
}
} // namespace noolith::ui
