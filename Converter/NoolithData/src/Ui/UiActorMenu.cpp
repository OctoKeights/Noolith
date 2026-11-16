#include "NoolithData/Ui/UiActorMenu.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace noolith::ui
{
using namespace noolith::game;

namespace
{
constexpr float kIconCell = 50.0f; // INV_GRID_WIDTH

std::string Translate(const std::string& id) { return HasUI() ? UI().strings.Translate(id) : id; }

std::string Currency()
{
    if (HasUI() && UI().strings.Has("st_currency"))
        return UI().strings.Translate("st_currency");
    return "RU";
}

std::string Format(const char* format, double value, const std::string& unit)
{
    char buf[128];
    std::snprintf(buf, sizeof(buf), format, value, unit.c_str());
    return buf;
}
} // namespace

// --- InventoryCellItem -------------------------------------------------------------------------

InventoryCellItem::InventoryCellItem(game::Item* gameItem)
{
    data = gameItem;
    InitDecorations();
    if (gameItem && gameItem->info)
    {
        gridSize = Vec2i(gameItem->info->gridWidth, gameItem->info->gridHeight);
        InitTexture("ui\\ui_icon_equipment");
        SetTextureRect(Rect(gameItem->info->gridX * kIconCell, gameItem->info->gridY * kIconCell, (gameItem->info->gridX + gameItem->info->gridWidth) * kIconCell,
            (gameItem->info->gridY + gameItem->info->gridHeight) * kIconCell));
        SetStretchTexture(true);
    }
    UpdateItemText();
}

bool InventoryCellItem::EqualTo(const CellItem* other) const
{
    const auto* o = dynamic_cast<const InventoryCellItem*>(other);
    if (!o || !o->Item() || !Item())
        return false;
    // CUIInventoryCellItem::EqualTo: the same section in about the same condition (food: the same portions).
    return o->Item()->section == Item()->section && std::fabs(o->Item()->condition - Item()->condition) < 0.01f &&
           o->Item()->portions == Item()->portions && (!Item()->info || !Item()->info->IsWeapon());
}

void InventoryCellItem::UpdateItemText()
{
    const game::Item* gameItem = Item();
    if (gameItem && gameItem->info && gameItem->info->kind == ItemKind::Ammo)
    {
        // CUIAmmoCellItem: the rounds in all the boxes.
        int rounds = gameItem->ammo;
        for (const CellItem* c : childs)
            if (const auto* ic = dynamic_cast<const InventoryCellItem*>(c); ic && ic->Item())
                rounds += ic->Item()->ammo;
        SetCountText(std::to_string(rounds));
        return;
    }
    CellItem::UpdateItemText();
}

float InventoryCellItem::ConditionValue() const
{
    const game::Item* gameItem = Item();
    if (!gameItem || !gameItem->info)
        return -1.0f;
    if (gameItem->info->kind == ItemKind::Eatable && gameItem->info->portions > 1)
        return static_cast<float>(gameItem->portions) / static_cast<float>(gameItem->info->portions);
    return gameItem->info->usingCondition ? gameItem->condition : -1.0f;
}

// --- PropertiesBox -----------------------------------------------------------------------------

PropertiesBox::PropertiesBox() : FrameWindow("property_box") { Show(false); }

void PropertiesBox::Init(const XmlReader& xml)
{
    const std::string texture = xml.Read("properties_box:texture", 0, "ui_inGame2_demo_player_info_window");
    InitTexture(texture);
    if (const XmlNode* list = xml.NavigateToNode("properties_box:list"))
    {
        itemHeight = xml.ReadAttribFlt(list, "item_height", 18.0f);
        left = xml.ReadAttribFlt(list, "left_ident", 20.0f);
        right = xml.ReadAttribFlt(list, "right_ident", 10.0f);
        bottom = xml.ReadAttribFlt(list, "bottom_indent", 10.0f);
        XmlInit::InitFont(xml, "properties_box:list:font", 0, color, font);
        Color selected;
        const Font* unused = nullptr;
        if (xml.NavigateToNode("properties_box:list:font_s"))
        {
            XmlInit::InitFont(xml, "properties_box:list:font_s", 0, selected, unused);
            colorSelected = selected;
        }
    }
    if (!font && HasUI())
        font = UI().fonts.Default();
}

void PropertiesBox::RemoveAll()
{
    items.clear();
    hovered = -1;
}

void PropertiesBox::AddItem(const std::string& stringId, int tag, void* data)
{
    items.push_back({Translate(stringId), tag, data});
    // AutoUpdateSize: as wide as the longest text, as tall as the items.
    float w = 0.0f;
    for (const Entry& e : items)
        w = std::max(w, font ? font->Width(e.text) : 100.0f);
    SetWndSize(Vec2(w + left + right + 10.0f, items.size() * itemHeight + top + bottom));
}

void PropertiesBox::ShowAt(const Rect& parentRect, const Vec2& point)
{
    // CUIPropertiesBox::Show: left of the point if there's room, above it if not below.
    const Vec2 size = GetWndSize();
    Vec2 pos;
    if (point.x - size.x > parentRect.x1 && point.y + size.y < parentRect.y2)
        pos.set(point.x - size.x, point.y);
    else if (point.x - size.x > parentRect.x1 && point.y - size.y > parentRect.y1)
        pos.set(point.x - size.x, point.y - size.y);
    else if (point.x + size.x < parentRect.x2 && point.y - size.y > parentRect.y1)
        pos.set(point.x, point.y - size.y);
    else
        pos = point;
    // The position is the parent's: the parent is the dialog covering the screen.
    if (parent)
    {
        const Rect p = parent->GetAbsoluteRect();
        pos.x -= p.x1;
        pos.y -= p.y1;
    }
    SetWndPos(pos);
    clickedTag = -1;
    clickedData = nullptr;
    hovered = -1;
    Show(true);
    if (parent)
    {
        parent->SetCapture(this, true);
        parent->SetKeyboardCapture(this, true);
    }
}

void PropertiesBox::Hide()
{
    Show(false);
    if (parent)
    {
        parent->SetCapture(this, false);
        parent->SetKeyboardCapture(this, false);
    }
}

bool PropertiesBox::OnMouseAction(float x, float y, int mouseAction)
{
    cursorPos.set(x, y);
    const bool over = x >= 0.0f && y >= 0.0f && x < GetWidth() && y < GetHeight();
    const int index = over ? static_cast<int>(std::floor((y - top) / itemHeight)) : -1;
    hovered = index >= 0 && index < static_cast<int>(items.size()) ? index : -1;
    if ((mouseAction == WINDOW_LBUTTON_DOWN || mouseAction == WINDOW_RBUTTON_DOWN || mouseAction == WINDOW_LBUTTON_DB_CLICK) && !over)
    {
        Hide();
        return true;
    }
    if ((mouseAction == WINDOW_LBUTTON_DOWN || mouseAction == WINDOW_LBUTTON_DB_CLICK) && hovered >= 0)
    {
        clickedTag = items[static_cast<std::size_t>(hovered)].tag;
        clickedData = items[static_cast<std::size_t>(hovered)].data;
        Hide();
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, PROPERTY_CLICKED);
        return true;
    }
    return true;
}

bool PropertiesBox::OnKeyboardAction(int dik, int keyboardAction)
{
    if (keyboardAction == WINDOW_KEY_PRESSED && dik == KeyCodeFromName("kESCAPE"))
    {
        Hide();
        return true;
    }
    return true;
}

void PropertiesBox::Draw()
{
    FrameWindow::Draw();
    if (!font)
        return;
    const Rect r = GetAbsoluteRect();
    for (std::size_t i = 0; i < items.size(); ++i)
    {
        const float y = r.y1 + top + i * itemHeight + (itemHeight - font->Height()) / 2.0f;
        DrawText(*font, items[i].text, r.x1 + left, y, static_cast<int>(i) == hovered ? colorSelected : color);
    }
}

// --- ItemInfoWnd -------------------------------------------------------------------------------

ItemInfoWnd::ItemInfoWnd() : Window("CUIItemInfo") {}

bool ItemInfoWnd::Init()
{
    if (!HasUI())
        return false;
    XmlReader xml;
    if (!UI().LoadXml(xml, "actor_menu_item.xml"))
        return false;
    using namespace XmlInit;
    InitWindow(xml, "main_frame", 0, this);
    delayMs = xml.ReadAttribFlt("main_frame", 0, "delay", 810.0f);
    frame = CreateFrameWindow(xml, "background_frame", this);
    name = CreateStatic(xml, "static_name", this);
    weight = CreateStatic(xml, "static_weight", this);
    cost = CreateStatic(xml, "static_cost", this);
    line = CreateStatic(xml, "description_line", this);
    if (const XmlNode* d = xml.NavigateToNode("descr_list"))
    {
        descriptionPos = Vec2(xml.ReadAttribFlt(d, "x"), xml.ReadAttribFlt(d, "y"));
        descriptionWidth = xml.ReadAttribFlt(d, "width", 265.0f);
        description = new Static("description");
        description->SetAutoDelete(true);
        AttachChild(description);
        description->SetWndPos(descriptionPos);
        description->SetWndSize(Vec2(descriptionWidth, 20.0f));
        description->SetTextComplexMode(true);
        Color c = kWhite;
        const Font* f = nullptr;
        InitFont(xml, "descr_list:font", 0, c, f);
        description->SetFont(f ? f : UI().fonts.Default());
        description->SetTextColor(c);
    }
    Show(false);
    return true;
}

void ItemInfoWnd::SetItem(const game::Item* item, const game::Actor* actor)
{
    (void)actor;
    if (!item || !item->info)
    {
        Show(false);
        return;
    }
    const ItemInfo& info = *item->info;
    float y = 20.0f;
    if (name)
    {
        name->SetText(Translate(info.name));
        name->AdjustHeightToText();
        y = name->GetWndPos().y + name->GetHeight() + 4.0f;
    }
    const std::string kg = Translate("st_kg");
    if (weight)
    {
        weight->SetText(Format("%3.2f %s", item->Weight(), kg));
        weight->SetWndPos(Vec2(weight->GetWndPos().x, y));
    }
    if (cost)
    {
        cost->SetText(Format("%.0f %s", std::floor(item->Cost()), Currency()));
        cost->SetWndPos(Vec2(cost->GetWndPos().x, y));
    }
    y += 20.0f;
    if (line)
    {
        line->SetWndPos(Vec2(line->GetWndPos().x, y));
        y += line->GetHeight() + 2.0f;
    }
    if (description)
    {
        description->SetWndPos(Vec2(descriptionPos.x, y));
        description->SetText(info.description.empty() ? std::string() : Translate(info.description));
        description->AdjustHeightToText();
        y += description->GetHeight();
    }
    SetHeight(y + 20.0f);
    if (frame)
        frame->SetWndSize(GetWndSize());
}

void ItemInfoWnd::Draw()
{
    if (frame)
        frame->SetWndSize(GetWndSize());
    Window::Draw();
}

// --- ActorMenu ---------------------------------------------------------------------------------

ActorMenu::ActorMenu() : DialogWnd("CUIActorMenu") {}

ActorMenu::~ActorMenu()
{
    if (DragDropList::DragItem())
        DragDropList::EndDrag();
}

bool ActorMenu::Init()
{
    if (!HasUI())
        return false;
    XmlReader xml;
    if (!UI().LoadXml(xml, "actor_menu.xml"))
        return InitSoc();
    using namespace XmlInit;
    InitWindow(xml, "main", 0, this);
    leftBackground = CreateStatic(xml, "left_background", this);

    if (Window* info = CreateWindow(xml, "actor_ch_info", this))
    {
        XmlScope scope(xml, xml.NavigateToNode("actor_ch_info"));
        name = CreateStatic(xml, "name_static", info);
        community = CreateStatic(xml, "community_static", info);
        icon = CreateStatic(xml, "icon", info);
        if (icon)
            icon->SetStretchTexture(true);
    }
    money = CreateStatic(xml, "actor_money_static", this);
    if ((partnerInfo = CreateWindow(xml, "partner_ch_info", this)) != nullptr)
    {
        XmlScope scope(xml, xml.NavigateToNode("partner_ch_info"));
        partnerName = CreateStatic(xml, "name_static", partnerInfo);
        partnerCommunity = CreateStatic(xml, "community_static", partnerInfo);
        partnerIcon = CreateStatic(xml, "icon", partnerInfo);
        if (partnerIcon)
            partnerIcon->SetStretchTexture(true);
        // CUICharacterInfo: a dead person's portrait is tinted (icon:deadbody).
        if (xml.NavigateToNode("icon:deadbody"))
            partnerDeadColor = ColorArgb(static_cast<unsigned>(xml.ReadAttribInt("icon:deadbody", 0, "a", 255)), static_cast<unsigned>(xml.ReadAttribInt("icon:deadbody", 0, "r", 255)),
                static_cast<unsigned>(xml.ReadAttribInt("icon:deadbody", 0, "g", 255)), static_cast<unsigned>(xml.ReadAttribInt("icon:deadbody", 0, "b", 255)));
    }

    // The slots' highlights (shown while an item for them is dragged).
    Static* highlights[ListCount] = {};
    highlights[PistolList] = CreateStatic(xml, "inv_slot2_highlight", this);
    highlights[AutomaticList] = CreateStatic(xml, "inv_slot3_highlight", this);
    highlights[OutfitList] = CreateStatic(xml, "outfit_slot_highlight", this);
    highlights[HelmetList] = CreateStatic(xml, "helmet_slot_highlight", this);
    highlights[DetectorList] = CreateStatic(xml, "detector_slot_highlight", this);
    highlights[QuickList] = CreateStatic(xml, "quick_slot_highlight", this);
    highlights[BeltList] = CreateStatic(xml, "artefact_slot_highlight", this);
    float highlightDx[ListCount] = {};
    highlightDx[QuickList] = xml.ReadAttribFlt("quick_slot_highlight", 0, "dx", 0.0f);
    highlightDx[BeltList] = xml.ReadAttribFlt("artefact_slot_highlight", 0, "dx", 0.0f);
    for (Static* h : highlights)
        if (h)
        {
            h->Show(false);
            h->SetCustomDraw(true); // the list draws it, under its cells
        }

    for (int i = 0; i < 4; ++i)
        quickTexts[static_cast<std::size_t>(i)] = CreateStatic(xml, "quick_slot" + std::to_string(i + 1) + "_text", this);
    slotConditions[0] = CreateProgressBar(xml, "progess_bar_weapon1", this);
    slotConditions[1] = CreateProgressBar(xml, "progess_bar_weapon2", this);
    slotConditions[2] = CreateProgressBar(xml, "progess_bar_outfit", this);
    slotConditions[3] = CreateProgressBar(xml, "progess_bar_helmet", this);

    CreateStatic(xml, "actor_weight_caption", this);
    weight = CreateStatic(xml, "actor_weight", this);
    weightMax = CreateStatic(xml, "actor_weight_max", this);
    Static* beltBlocker = CreateStatic(xml, "belt_list_over", this);
    Static* helmetBlocker = CreateStatic(xml, "helmet_over", this);
    for (Static* b : {beltBlocker, helmetBlocker})
        if (b)
            b->SetCustomDraw(true);

    static const char* const kLists[ListCount] = {"dragdrop_pistol", "dragdrop_automatic", "dragdrop_outfit", "dragdrop_helmet",
        "dragdrop_detector", "dragdrop_belt", "dragdrop_bag", "dragdrop_trash", "dragdrop_quick_slots", "dragdrop_deadbody_bag",
        "dragdrop_actor_trade", "dragdrop_actor_trade_bag", "dragdrop_partner_trade", "dragdrop_partner_bag"};
    for (int i = 0; i < ListCount; ++i)
    {
        lists[static_cast<std::size_t>(i)] = CreateDragDropList(xml, kLists[i], this);
        if (lists[static_cast<std::size_t>(i)])
        {
            lists[static_cast<std::size_t>(i)]->SetMessageTarget(this);
            lists[static_cast<std::size_t>(i)]->highlighter = highlights[i];
            lists[static_cast<std::size_t>(i)]->highlighterSpacing = Vec2(highlightDx[i], 0.0f);
        }
    }
    if (DragDropList* belt = lists[BeltList])
    {
        belt->blocker = beltBlocker;
        belt->blockerSpacing = Vec2(xml.ReadAttribFlt("belt_list_over", 0, "dx", 0.0f), 0.0f);
        belt->maxCapacity = belt->CellsCapacity();
    }
    if (DragDropList* helmet = lists[HelmetList])
    {
        helmet->blocker = helmetBlocker;
        helmet->maxCapacity = helmet->CellsCapacity();
    }

    exitButton = Create3tButton(xml, "exit_button", this);
    partnerWeightCaption = CreateStatic(xml, "partner_weight_caption", this);
    partnerWeight = CreateStatic(xml, "partner_weight", this);
    takeAllButton = Create3tButton(xml, "takeall_button", this);
    // The trade window: the partner's money, the two bars (CUITradeBar) and the buttons.
    partnerMoney = CreateStatic(xml, "partner_money_static", this);
    auto bar = [&](const char* node, TradeBar& out) {
        if ((out.wnd = CreateStatic(xml, node, this)) == nullptr)
            return;
        XmlScope scope(xml, xml.NavigateToNode(node));
        CreateStatic(xml, "trade_caption", out.wnd);
        out.price = CreateStatic(xml, "trade_price", out.wnd);
        out.weight = CreateStatic(xml, "trade_weight_max", out.wnd);
    };
    bar("left_delimiter", partnerBar);
    bar("right_delimiter", actorBar);
    buyButton = Create3tButton(xml, "trade_buy_button", this);
    sellButton = Create3tButton(xml, "trade_sell_button", this);

    // ui_actor_state_wnd
    if (Window* state = CreateWindow(xml, "actor_state_info", this))
    {
        XmlScope scope(xml, xml.NavigateToNode("actor_state_info"));
        if (Window* h = CreateWindow(xml, "health_state", state))
        {
            XmlScope s2(xml, xml.NavigateToNode("health_state"));
            healthState = CreateProgressBar(xml, "state_progress", h);
        }
        auto icons = [&](const char* path, std::array<Static*, 3>& out) {
            if (Window* w = CreateWindow(xml, path, state))
            {
                XmlScope s2(xml, xml.NavigateToNode(path));
                out[0] = CreateStatic(xml, "icon", w);
                out[1] = CreateStatic(xml, "icon2", w);
                out[2] = CreateStatic(xml, "icon3", w);
                for (Static* s : out)
                    if (s)
                        s->Show(false);
            }
        };
        icons("bleeding_state", bleedingIcons);
        icons("radiation_state", radiationIcons);
        static const char* const kSensors[] = {"radia_sensor", "acid_sensor", "shock_sensor", "fire_sensor", "psi_sensor", "wound_sensor",
            "fire_wound_sensor", "power_sensor"};
        for (std::size_t i = 0; i < sensors.size(); ++i)
            if (Window* w = CreateWindow(xml, kSensors[i], state))
            {
                XmlScope s2(xml, xml.NavigateToNode(kSensors[i]));
                sensors[i].icon = CreateStatic(xml, "icon", w);
                sensors[i].magnitude = xml.ReadAttribFlt("icon", 0, "magnitude", 100.0f);
                sensors[i].progress = CreateProgressBar(xml, "state_progress", w);
            }
    }

    // Sounds (InitSounds).
    static const char* const kSounds[] = {"snd_open", "snd_close", "snd_item_to_slot", "snd_item_to_belt", "snd_item_to_ruck",
        "snd_properties", "snd_drop_item", "snd_attach_addon", "snd_detach_addon", "snd_item_use"};
    for (std::size_t i = 0; i < sounds.size(); ++i)
        sounds[i] = xml.Read(std::string("action_sounds:") + kSounds[i], 0, "");

    properties = new PropertiesBox();
    properties->SetAutoDelete(true);
    properties->Init(xml);
    AttachChild(properties);
    properties->SetMessageTarget(this);
    properties->Show(false);

    itemInfo = new ItemInfoWnd();
    itemInfo->SetAutoDelete(true);
    itemInfo->SetCustomDraw(true); // drawn last, over everything
    AttachChild(itemInfo);
    itemInfo->Init();
    ApplyMode();
    return true;
}

bool ActorMenu::InitSoc()
{
    using namespace XmlInit;
    XmlReader inventory, carbody, tradeXml;
    if (!UI().LoadXml(inventory, "inventory_new.xml"))
        return false;
    socLayout = true;
    SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    auto modeWindow = [this](int mode) {
        Window* w = new Window();
        w->SetAutoDelete(true);
        w->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
        AttachChild(w);
        socModes[static_cast<std::size_t>(mode)].wnd = w;
        return w;
    };
    auto setUp = [this](ListId id, DragDropList* list) {
        lists[static_cast<std::size_t>(id)] = list;
        if (list)
            list->SetMessageTarget(this);
        return list;
    };
    // CUICharacterInfo from trade_character.xml inside a static_icon.
    auto character = [](XmlReader& characterXml, Static* parent, Static*& nameOut, Static*& communityOut, Static*& iconOut) {
        if (!parent)
            return;
        iconOut = CreateStatic(characterXml, "icon_static", parent);
        if (iconOut)
            iconOut->SetStretchTexture(true);
        nameOut = CreateStatic(characterXml, "name_static", parent);
        CreateStatic(characterXml, "community_caption", parent);
        communityOut = CreateStatic(characterXml, "community_static", parent);
    };
    XmlReader characterXml;
    const bool haveCharacter = UI().LoadXml(characterXml, "trade_character.xml");

    // The inventory (CUIInventoryWnd::Init).
    {
        SocMode& m = socModes[0];
        Window* w = modeWindow(0);
        CreateStatic(inventory, "belt_slots", w);
        CreateStatic(inventory, "back", w);
        CreateStatic(inventory, "bottom_static", w);
        Static* bagWnd = CreateStatic(inventory, "bag_static", w);
        m.money = CreateStatic(inventory, "money_static", w);
        CreateStatic(inventory, "descr_static", w);
        if (Static* progress = CreateStatic(inventory, "progress_background", w))
        {
            healthState = CreateProgressBar(inventory, "progress_bar_health", progress);
            sensors[4].progress = CreateProgressBar(inventory, "progress_bar_psy", progress);
            sensors[0].progress = CreateProgressBar(inventory, "progress_bar_radiation", progress);
        }
        m.bag = CreateDragDropList(inventory, "dragdrop_bag", bagWnd ? static_cast<Window*>(bagWnd) : w);
        if (m.bag)
            m.bag->SetMessageTarget(this);
        if (DragDropList* belt = setUp(BeltList, CreateDragDropList(inventory, "dragdrop_belt", w)))
            belt->maxCapacity = belt->CellsCapacity();
        setUp(OutfitList, CreateDragDropList(inventory, "dragdrop_outfit", w));
        setUp(PistolList, CreateDragDropList(inventory, "dragdrop_pistol", w));
        setUp(AutomaticList, CreateDragDropList(inventory, "dragdrop_automatic", w));
        m.exit = Create3tButton(inventory, "exit_button", w);
    }
    // The search of a body or a box (CUICarBodyWnd::Init): our things left, theirs right.
    if (UI().LoadXml(carbody, "carbody_new.xml"))
    {
        SocMode& m = socModes[1];
        Window* w = modeWindow(1);
        CreateStatic(carbody, "top_background", w);
        CreateStatic(carbody, "bottom_background", w);
        Static* ours = CreateStatic(carbody, "static_icon", w, 0);
        Static* theirs = CreateStatic(carbody, "static_icon", w, 1);
        if (haveCharacter)
        {
            character(characterXml, ours, m.name, m.community, m.icon);
            character(characterXml, theirs, m.partnerName, m.partnerCommunity, m.partnerIcon);
        }
        m.partnerInfo = theirs;
        Static* ourBag = CreateStatic(carbody, "our_bag_static", w);
        Static* othersBag = CreateStatic(carbody, "others_bag_static", w);
        CreateFrameWindow(carbody, "frame_window", w);
        m.bag = CreateDragDropList(carbody, "dragdrop_list_our", ourBag ? static_cast<Window*>(ourBag) : w);
        if (m.bag)
            m.bag->SetMessageTarget(this);
        setUp(DeadBodyList, CreateDragDropList(carbody, "dragdrop_list_other", othersBag ? static_cast<Window*>(othersBag) : w));
        takeAllButton = Create3tButton(carbody, "take_all_btn", w);
    }
    // The trade (CUITradeWnd::Init): the two bags at the sides, the two offers in the middle,
    // one button that makes the whole deal and one that goes back to the talk.
    if (UI().LoadXml(tradeXml, "trade.xml"))
    {
        SocMode& m = socModes[2];
        Window* w = modeWindow(2);
        CreateStatic(tradeXml, "top_background", w);
        CreateStatic(tradeXml, "bottom_background", w);
        Static* ours = CreateStatic(tradeXml, "static_icon", w, 0);
        Static* theirs = CreateStatic(tradeXml, "static_icon", w, 1);
        if (haveCharacter)
        {
            character(characterXml, ours, m.name, m.community, m.icon);
            character(characterXml, theirs, m.partnerName, m.partnerCommunity, m.partnerIcon);
        }
        m.partnerInfo = theirs;
        Static* ourBag = CreateStatic(tradeXml, "our_bag_static", w);
        Static* othersBag = CreateStatic(tradeXml, "others_bag_static", w);
        Static* ourTrade = CreateStatic(tradeXml, "static", w, 0);
        Static* othersTrade = CreateStatic(tradeXml, "static", w, 1);
        m.money = CreateStatic(tradeXml, "our_money_static", ourBag ? static_cast<Window*>(ourBag) : w);
        partnerMoney = CreateStatic(tradeXml, "other_money_static", othersBag ? static_cast<Window*>(othersBag) : w);
        setUp(ActorTradeBagList, CreateDragDropList(tradeXml, "dragdrop_list", ourBag ? static_cast<Window*>(ourBag) : w, 0));
        setUp(PartnerBagList, CreateDragDropList(tradeXml, "dragdrop_list", othersBag ? static_cast<Window*>(othersBag) : w, 1));
        setUp(ActorTradeList, CreateDragDropList(tradeXml, "dragdrop_list", ourTrade ? static_cast<Window*>(ourTrade) : w, 2));
        setUp(PartnerTradeList, CreateDragDropList(tradeXml, "dragdrop_list", othersTrade ? static_cast<Window*>(othersTrade) : w, 3));
        // The prices over the two offers (price_mt_static: "your items, price: N").
        auto price = [&](Static* parent, TradeBar& bar) {
            if (!parent || !tradeXml.NavigateToNode("price_mt_static"))
                return;
            bar.wnd = parent;
            bar.price = new Static("price");
            bar.price->SetAutoDelete(true);
            bar.price->SetWndRect(Rect(tradeXml.ReadAttribFlt("price_mt_static", 0, "x", 0.0f), tradeXml.ReadAttribFlt("price_mt_static", 0, "y", 0.0f),
                tradeXml.ReadAttribFlt("price_mt_static", 0, "x", 0.0f) + tradeXml.ReadAttribFlt("price_mt_static", 0, "width", 300.0f),
                tradeXml.ReadAttribFlt("price_mt_static", 0, "y", 0.0f) + tradeXml.ReadAttribFlt("price_mt_static", 0, "height", 40.0f)));
            if (const Font* font = UI().fonts.Get("graffiti22"))
                bar.price->SetFont(font);
            bar.price->SetTextColor(ColorArgb(255, 240, 215, 185));
            parent->AttachChild(bar.price);
        };
        price(ourTrade, actorBar);
        price(othersTrade, partnerBar);
        buyButton = Create3tButton(tradeXml, "button", w, 0);
        m.exit = Create3tButton(tradeXml, "button", w, 1);
    }

    static const char* const kSounds[] = {"snd_open", "snd_close", "snd_item_to_slot", "snd_item_to_belt", "snd_item_to_ruck",
        "snd_properties", "snd_drop_item", "snd_attach_addon", "snd_detach_addon", "snd_item_use"};
    for (std::size_t i = 0; i < sounds.size(); ++i)
        sounds[i] = inventory.Read(std::string("action_sounds:") + kSounds[i], 0, "");

    properties = new PropertiesBox();
    properties->SetAutoDelete(true);
    properties->Init(inventory);
    AttachChild(properties);
    properties->SetMessageTarget(this);
    properties->Show(false);

    itemInfo = new ItemInfoWnd();
    itemInfo->SetAutoDelete(true);
    itemInfo->SetCustomDraw(true);
    AttachChild(itemInfo);
    itemInfo->Init();
    ApplyMode();
    return true;
}

void ActorMenu::SetTrade(TradePartner* partner)
{
    if (trade == partner)
        return;
    trade = partner;
    if (partner)
        search = nullptr;
    actorOffer.clear();
    partnerOffer.clear();
    ApplyMode();
    if (IsShown())
        dirty = true;
}

void ActorMenu::SetSearch(SearchPartner* partner)
{
    if (search == partner)
        return;
    search = partner;
    if (partner)
    {
        trade = nullptr;
        actorOffer.clear();
        partnerOffer.clear();
    }
    ApplyMode();
    if (IsShown())
        dirty = true;
}

// InitInventoryMode, InitDeadBodySearchMode, InitTradeMode and their DeInit: what each mode shows.
void ActorMenu::ApplyMode()
{
    const bool searching = search != nullptr, trading = trade != nullptr;
    auto show = [](Window* w, bool on) {
        if (w)
            w->Show(on);
    };
    if (socLayout)
    {
        // One of the three windows; the parts each has of its own stand in for the shared ones.
        const std::size_t mode = trading ? 2u : searching ? 1u : 0u;
        for (std::size_t i = 0; i < socModes.size(); ++i)
            show(socModes[i].wnd, i == mode);
        const SocMode& m = socModes[mode];
        if (lists[BagList] && lists[BagList] != m.bag)
            lists[BagList]->ClearAll(true);
        lists[BagList] = m.bag;
        name = m.name;
        community = m.community;
        icon = m.icon;
        partnerInfo = m.partnerInfo;
        partnerName = m.partnerName;
        partnerCommunity = m.partnerCommunity;
        partnerIcon = m.partnerIcon;
        money = m.money;
        exitButton = m.exit;
    }
    show(lists[DeadBodyList], searching);
    show(lists[TrashList], !searching && !trading);
    show(lists[BagList], !trading);
    for (ListId id : {ActorTradeList, ActorTradeBagList, PartnerTradeList, PartnerBagList})
        show(lists[id], trading);
    show(leftBackground, searching || trading);
    show(partnerWeightCaption, searching || trading);
    show(partnerWeight, searching || trading);
    show(takeAllButton, searching);
    show(partnerInfo, (searching && search->person) || trading);
    show(partnerMoney, trading);
    show(actorBar.wnd, trading);
    show(partnerBar.wnd, trading);
    show(buyButton, trading);
    show(sellButton, trading);
}

bool ActorMenu::Offered(const std::vector<game::Item*>& offer, const game::Item* item)
{
    return std::find(offer.begin(), offer.end(), item) != offer.end();
}

void ActorMenu::Withdraw(std::vector<game::Item*>& offer, const game::Item* item)
{
    offer.erase(std::remove(offer.begin(), offer.end(), item), offer.end());
}

// CUIActorMenu::CanMoveToPartner: they buy it, and can carry it with what's already offered.
bool ActorMenu::CanMoveToPartner(const game::Item* item) const
{
    if (!trade || !item || !item->info || item->info->questItem || !trade->Buys(item))
        return false;
    float offered = 0.0f, asked = 0.0f;
    for (const game::Item* i : actorOffer)
        offered += i->Weight();
    for (const game::Item* i : partnerOffer)
        asked += i->Weight();
    return trade->Weight() - asked + offered + item->Weight() <= trade->MaxWeight();
}

// CUIActorMenu::ToActorTrade: one of the actor's things onto the table (out of its slot first).
bool ActorMenu::ToActorTrade(game::Item* item)
{
    if (!trade || !actor || !item || actor->inventory.Find(item->id) != item || Offered(actorOffer, item) || !CanMoveToPartner(item))
        return false;
    if (item->place != Place::Ruck)
    {
        if (actor->activeSlot == item->slot && item->place == Place::Slot)
            actor->activeSlot = NO_SLOT;
        actor->inventory.ToRuck(item);
    }
    actorOffer.push_back(item);
    PlayActionSound("ruck");
    dirty = true;
    return true;
}

// CUIActorMenu::ToPartnerTrade: one of theirs onto the table.
bool ActorMenu::ToPartnerTrade(game::Item* item)
{
    if (!trade || !item || Offered(partnerOffer, item))
        return false;
    bool theirs = false;
    for (const game::Item* i : trade->Items())
        theirs = theirs || i == item;
    if (!theirs)
        return false;
    partnerOffer.push_back(item);
    PlayActionSound("ruck");
    dirty = true;
    return true;
}

// CUIActorMenu::UpdatePrices, UpdatePartnerBag and CUITradeBar::UpdateData.
void ActorMenu::UpdatePrices()
{
    if (!trade)
        return;
    const std::string kg = Translate("st_kg");
    int actorPrice = 0, partnerPrice = 0;
    float actorWeight = 0.0f, partnerWeight = 0.0f;
    for (const game::Item* i : actorOffer)
    {
        actorPrice += trade->Price(i, true);
        actorWeight += i->Weight();
    }
    for (const game::Item* i : partnerOffer)
    {
        partnerPrice += trade->Price(i, false);
        partnerWeight += i->Weight();
    }
    auto set = [&](TradeBar& bar, int price, float weightKg) {
        if (bar.price)
            bar.price->SetText(std::to_string(price) + " " + Currency());
        if (bar.weight)
            bar.weight->SetText(Format("(%.1f %s)", weightKg, kg));
    };
    set(actorBar, actorPrice, actorWeight);
    set(partnerBar, partnerPrice, partnerWeight);
    if (partnerMoney)
    {
        const int theirs = trade->Money();
        partnerMoney->SetText((theirs < 0 ? std::string("---") : std::to_string(theirs)) + " " + Currency());
    }
}

// OnBtnPerformTradeBuy / OnBtnPerformTradeSell (OnBtnPerformTrade with both): the money is there
// or the deal isn't made.
void ActorMenu::PerformTrade(bool buy, bool sell)
{
    if (!trade || !actor)
        return;
    const std::vector<game::Item*> fromActor = sell ? actorOffer : std::vector<game::Item*>();
    const std::vector<game::Item*> toActor = buy ? partnerOffer : std::vector<game::Item*>();
    if (fromActor.empty() && toActor.empty())
        return;
    int actorPrice = 0, partnerPrice = 0;
    for (const game::Item* i : fromActor)
        actorPrice += trade->Price(i, true);
    for (const game::Item* i : toActor)
        partnerPrice += trade->Price(i, false);
    const int delta = actorPrice - partnerPrice;
    const int theirs = trade->Money();
    const bool actorCan = actor->money + delta >= 0;
    const bool partnerCan = theirs < 0 || theirs - delta >= 0 || !sell;
    if (actorCan && partnerCan)
    {
        trade->Perform(fromActor, toActor, actorPrice, partnerPrice);
        Forget();
        if (sell)
            actorOffer.clear();
        if (buy)
            partnerOffer.clear();
        PlayActionSound("ruck");
    }
    else if (showMessage)
    {
        if (!actorCan)
            showMessage("not_enough_money_actor", "not_enough_money_mine");
        else
            showMessage("not_enough_money_partner", "not_enough_money_other");
    }
    dirty = true;
}

// A cell outlives its item until the lists are made again: one given away, used up or dropped
// by an earlier event of the same frame is not to be touched by a later one.
bool ActorMenu::Known(const game::Item* item) const
{
    if (!item || !actor)
        return false;
    for (const game::Item* i : actor->inventory.All())
        if (i == item)
            return true;
    return PartnerHas(item);
}

// After an item may have gone (used up, dropped, given, taken, traded): nothing here points at
// it any more. (The cells do until the lists are made again; their events ask Known.)
void ActorMenu::Forget()
{
    if (!actor)
        return;
    const std::vector<game::Item*> mine = actor->inventory.All();
    actorOffer.erase(std::remove_if(actorOffer.begin(), actorOffer.end(), [&](const game::Item* i) { return std::find(mine.begin(), mine.end(), i) == mine.end(); }), actorOffer.end());
    partnerOffer.erase(std::remove_if(partnerOffer.begin(), partnerOffer.end(), [&](const game::Item* i) { return !PartnerHas(i); }), partnerOffer.end());
    if (focused && !Known(focused))
        focused = nullptr;
    if (propertiesItem && !Known(propertiesItem))
        propertiesItem = nullptr;
}

bool ActorMenu::PartnerHas(const game::Item* item) const
{
    if (!item)
        return false;
    if (search)
        for (const game::Item* i : search->Items())
            if (i == item)
                return true;
    if (trade)
        for (const game::Item* i : trade->Items())
            if (i == item)
                return true;
    return false;
}

// ToBag for an item that isn't the actor's: move_item_from_to(partner, actor).
bool ActorMenu::TakeFromPartner(game::Item* item)
{
    if (!search || !PartnerHas(item))
        return false;
    search->Take(item);
    Forget();
    PlayActionSound("ruck");
    dirty = true;
    return true;
}

// CUIActorMenu::ToDeadBodyBag: not a quest item, and only if they take things.
bool ActorMenu::ToDeadBodyBag(game::Item* item)
{
    if (!search || !actor || !item || !item->info || item->info->questItem || actor->inventory.Find(item->id) != item)
        return false;
    if (actor->activeSlot == item->slot && item->place == Place::Slot)
        actor->activeSlot = NO_SLOT;
    if (!search->Give(item))
        return false;
    Forget();
    PlayActionSound("ruck");
    dirty = true;
    return true;
}

// CUIActorMenu::TakeAllFromPartner: every cell of their list with the items stacked on it.
void ActorMenu::TakeAllFromPartner()
{
    if (!search)
        return;
    const std::vector<game::Item*> items = search->Items();
    for (game::Item* item : items)
        search->Take(item);
    Forget();
    if (!items.empty())
        PlayActionSound("ruck");
    dirty = true;
}

void ActorMenu::SetActor(game::Actor* a)
{
    actor = a;
    UpdateContents();
}

void ActorMenu::Clear()
{
    focused = nullptr;
    if (itemInfo)
        itemInfo->Show(false);
    for (DragDropList* l : lists)
        if (l)
            l->ClearAll(true);
}

void ActorMenu::AddToList(ListId id, game::Item* item)
{
    DragDropList* list = lists[static_cast<std::size_t>(id)];
    if (!list || !item || !item->info)
        return;
    list->SetItem(new InventoryCellItem(item));
}

void ActorMenu::UpdateContents()
{
    dirty = false;
    Clear();
    if (!actor)
        return;
    Forget();
    Inventory& inv = actor->inventory;
    AddToList(PistolList, inv.ItemFromSlot(INV_SLOT_2));
    AddToList(AutomaticList, inv.ItemFromSlot(INV_SLOT_3));
    AddToList(OutfitList, inv.ItemFromSlot(OUTFIT_SLOT));
    AddToList(HelmetList, inv.ItemFromSlot(HELMET_SLOT));
    AddToList(DetectorList, inv.ItemFromSlot(DETECTOR_SLOT));
    for (game::Item* i : inv.Belt())
        AddToList(BeltList, i);
    // CUIActorMenu::InitInventoryContents: the ruck, the bigger items first (GreaterRoomInRuck).
    std::vector<game::Item*> ruck = inv.Ruck();
    std::stable_sort(ruck.begin(), ruck.end(), [](const game::Item* a, const game::Item* b) {
        if (a->info->gridWidth != b->info->gridWidth)
            return a->info->gridWidth > b->info->gridWidth;
        if (a->info->gridHeight != b->info->gridHeight)
            return a->info->gridHeight > b->info->gridHeight;
        return a->section < b->section;
    });
    if (trade)
    {
        // InitTradeMode: the ruck in the trade's own list, what's offered on the table; what they
        // won't take is red (ColorizeItem).
        actorOffer.erase(std::remove_if(actorOffer.begin(), actorOffer.end(), [&](const game::Item* i) { return i->place != Place::Ruck; }),
            actorOffer.end());
        for (game::Item* i : ruck)
            AddToList(Offered(actorOffer, i) ? ActorTradeList : ActorTradeBagList, i);
        // InitPartnerInventoryContents: their things, the bigger first, but for what's on the table.
        std::vector<game::Item*> theirs = trade->Items();
        theirs.erase(std::remove_if(theirs.begin(), theirs.end(), [](const game::Item* i) { return !i || !i->info; }), theirs.end());
        partnerOffer.erase(std::remove_if(partnerOffer.begin(), partnerOffer.end(), [&](const game::Item* i) { return std::find(theirs.begin(), theirs.end(), i) == theirs.end(); }),
            partnerOffer.end());
        std::stable_sort(theirs.begin(), theirs.end(), [](const game::Item* a, const game::Item* b) {
            if (a->info->gridWidth != b->info->gridWidth)
                return a->info->gridWidth > b->info->gridWidth;
            if (a->info->gridHeight != b->info->gridHeight)
                return a->info->gridHeight > b->info->gridHeight;
            return a->section < b->section;
        });
        for (game::Item* i : theirs)
            AddToList(Offered(partnerOffer, i) ? PartnerTradeList : PartnerBagList, i);
        const Color red = ColorArgb(255, 255, 100, 100), white = ColorArgb(255, 255, 255, 255);
        for (ListId id : {ActorTradeBagList, PistolList, AutomaticList, OutfitList, HelmetList, DetectorList, BeltList})
            if (lists[id])
                for (CellItem* c : lists[id]->AllItems())
                    if (auto* cell = dynamic_cast<InventoryCellItem*>(c))
                        cell->SetTextureColor(CanMoveToPartner(cell->Item()) ? white : red);
    }
    else
        for (game::Item* i : ruck)
            AddToList(BagList, i);
    // InitDeadBodySearchMode: their things, the bigger first too.
    if (search)
    {
        std::vector<game::Item*> theirs = search->Items();
        theirs.erase(std::remove_if(theirs.begin(), theirs.end(), [](const game::Item* i) { return !i || !i->info; }), theirs.end());
        std::stable_sort(theirs.begin(), theirs.end(), [](const game::Item* a, const game::Item* b) {
            if (a->info->gridWidth != b->info->gridWidth)
                return a->info->gridWidth > b->info->gridWidth;
            if (a->info->gridHeight != b->info->gridHeight)
                return a->info->gridHeight > b->info->gridHeight;
            return a->section < b->section;
        });
        for (game::Item* i : theirs)
            AddToList(DeadBodyList, i);
    }
    // The belt's free cells: as many as the outfit holds.
    if (DragDropList* belt = lists[BeltList])
        belt->SetCellsCapacity(Vec2i(std::clamp(inv.BeltWidth(), 0, std::max(1, belt->maxCapacity.x)), 1));
    // An outfit with its own helmet locks the helmet's cell.
    if (DragDropList* helmet = lists[HelmetList]; helmet && inv.Catalogue())
    {
        const game::Item* outfit = inv.ItemFromSlot(OUTFIT_SLOT);
        const bool locked = outfit && !Ini::IsBool(inv.Catalogue()->String(outfit->section, "helmet_avaliable", "true"));
        helmet->SetCellsCapacity(locked ? Vec2i(0, 0) : helmet->maxCapacity);
    }
    // The quick slots: one cell each, the first item of the section (its count shown).
    if (DragDropList* quick = lists[QuickList])
        for (int q = 0; q < 4; ++q)
            if (game::Item* item = actor->QuickSlotItem(q))
            {
                auto* cell = new InventoryCellItem(item);
                quick->SetItem(cell, Vec2(quick->GetAbsoluteRect().x1 + q * (quick->CellSize().x + quick->CellsSpacing().x) + 1.0f,
                                         quick->GetAbsoluteRect().y1 + 1.0f));
                int count = 0;
                for (const game::Item* i : inv.All())
                    if (i->section == item->section)
                        count += std::max(1, i->portions);
                cell->SetCountText("x" + std::to_string(count));
            }
    UpdateInfo();
}

ActorMenu::ListId ActorMenu::ListOf(const DragDropList* list) const
{
    for (std::size_t i = 0; i < lists.size(); ++i)
        if (lists[i] && lists[i] == list)
            return static_cast<ListId>(i);
    return ListCount;
}

game::Item* ActorMenu::ItemOf(Window* sender) const
{
    auto* cell = dynamic_cast<InventoryCellItem*>(sender);
    return cell ? cell->Item() : nullptr;
}

void ActorMenu::PlayActionSound(const char* which)
{
    static const char* const kNames[] = {"open", "close", "slot", "belt", "ruck", "properties", "drop", "attach", "detach", "use"};
    for (std::size_t i = 0; i < sounds.size(); ++i)
        if (std::string(which) == kNames[i] && !sounds[i].empty())
        {
            if (playSound)
                playSound(sounds[i]);
            else if (HasUI() && UI().playSound)
                UI().playSound(sounds[i]);
        }
}

bool ActorMenu::ToSlot(game::Item* item, int slot)
{
    if (!actor || !item || !actor->inventory.ToSlot(item, slot))
        return false;
    PlayActionSound("slot");
    dirty = true;
    return true;
}

bool ActorMenu::ToRuck(game::Item* item)
{
    if (!actor || !item || item->place == Place::Ruck)
        return false;
    if (actor->activeSlot == item->slot && item->place == Place::Slot)
        actor->activeSlot = NO_SLOT;
    actor->inventory.ToRuck(item);
    PlayActionSound("ruck");
    dirty = true;
    return true;
}

bool ActorMenu::ToBelt(game::Item* item)
{
    if (!actor || !item || !actor->inventory.ToBelt(item))
        return false;
    PlayActionSound("belt");
    dirty = true;
    return true;
}

bool ActorMenu::Use(game::Item* item)
{
    if (!actor || !actor->Use(item))
        return false;
    Forget();
    PlayActionSound("use");
    dirty = true;
    return true;
}

void ActorMenu::Drop(game::Item* item, bool all)
{
    if (!actor || !item)
        return;
    const std::string section = item->section;
    std::vector<game::Item*> drop{item};
    if (all)
        for (game::Item* i : actor->inventory.All())
            if (i != item && i->section == section && i->place == item->place)
                drop.push_back(i);
    for (game::Item* i : drop)
    {
        if (actor->activeSlot == i->slot && i->place == Place::Slot)
            actor->activeSlot = NO_SLOT;
        const game::Item copy = *i;
        if (actor->Drop(i) && onDrop)
            onDrop(copy);
    }
    Forget();
    PlayActionSound("drop");
    dirty = true;
}

int ActorMenu::QuickSlotAt(const Vec2& absPos) const
{
    const DragDropList* quick = lists[QuickList];
    if (!quick)
        return -1;
    const Rect r = quick->GetAbsoluteRect();
    const float step = static_cast<float>(quick->CellSize().x + quick->CellsSpacing().x);
    const int index = static_cast<int>(std::floor((absPos.x - r.x1) / std::max(1.0f, step)));
    return index >= 0 && index < 4 ? index : -1;
}

void ActorMenu::OnItemDrop(InventoryCellItem* cell, DragDropList* target)
{
    game::Item* item = cell ? cell->Item() : nullptr;
    if (!actor || !item || !Known(item) || !item->info)
        return;
    const ListId from = ListOf(cell->OwnerList());
    const ListId to = ListOf(target);
    if (trade)
    {
        // The trade's four lists: onto the table and back; the actor's worn things as in the inventory.
        if (from == PartnerBagList || from == PartnerTradeList)
        {
            if (to == PartnerTradeList && from == PartnerBagList)
                ToPartnerTrade(item);
            else if (to == PartnerBagList && from == PartnerTradeList)
            {
                Withdraw(partnerOffer, item);
                dirty = true;
            }
            return;
        }
        if (to == PartnerBagList || to == PartnerTradeList || from == QuickList)
            return;
        if (to == ActorTradeList)
        {
            ToActorTrade(item);
            return;
        }
        if (from == ActorTradeList)
        {
            Withdraw(actorOffer, item);
            dirty = true;
            if (to == ActorTradeBagList)
                return;
        }
        else if (to == ActorTradeBagList)
        {
            if (from != ActorTradeBagList)
                ToRuck(item);
            return;
        }
    }
    if (from == DeadBodyList)
    {
        // Their things go to the backpack; inside their list they stay as they lie.
        if (to == BagList)
            TakeFromPartner(item);
        return;
    }
    if (to == DeadBodyList)
    {
        if (from != QuickList)
            ToDeadBodyBag(item);
        return;
    }
    if (from == QuickList)
    {
        // Out of a quick slot: the slot's emptied (the item stays where it is).
        if (to == QuickList)
        {
            const int q = QuickSlotAt(UI().cursor);
            for (std::string& s : actor->quickSlots)
                if (s == item->section)
                    s.clear();
            if (q >= 0)
                actor->quickSlots[static_cast<std::size_t>(q)] = item->section;
        }
        else
            for (std::string& s : actor->quickSlots)
                if (s == item->section)
                    s.clear();
        dirty = true;
        return;
    }
    if (from == to && to != BagList)
        return;
    switch (to)
    {
    case BagList:
        if (from == BagList)
        {
            // Moved inside the backpack: where it was dropped.
            if (DragDropList* bag = lists[BagList])
            {
                CellItem* moved = bag->RemoveItem(cell, false);
                bag->SetItem(moved, UI().cursor);
            }
            return;
        }
        ToRuck(item);
        break;
    case PistolList: ToSlot(item, INV_SLOT_2); break;
    case AutomaticList: ToSlot(item, INV_SLOT_3); break;
    case OutfitList: ToSlot(item, OUTFIT_SLOT); break;
    case HelmetList: ToSlot(item, HELMET_SLOT); break;
    case DetectorList: ToSlot(item, DETECTOR_SLOT); break;
    case BeltList: ToBelt(item); break;
    case TrashList: Drop(item, false); break;
    case QuickList:
        if (item->info->kind == ItemKind::Eatable)
        {
            const int q = QuickSlotAt(UI().cursor);
            if (q >= 0)
            {
                for (std::string& s : actor->quickSlots)
                    if (s == item->section)
                        s.clear();
                actor->quickSlots[static_cast<std::size_t>(q)] = item->section;
                PlayActionSound("slot");
                dirty = true;
            }
        }
        break;
    default: break;
    }
}

void ActorMenu::OnItemDbClick(InventoryCellItem* cell)
{
    game::Item* item = cell ? cell->Item() : nullptr;
    if (!actor || !item || !Known(item) || !item->info)
        return;
    const ListId from = ListOf(cell->OwnerList());
    if (from == QuickList)
    {
        Use(item);
        return;
    }
    if (trade && from != QuickList)
    {
        // CUIActorMenu::OnItemDbClick in the trade: onto the table and back.
        switch (from)
        {
        case ActorTradeBagList: ToActorTrade(item); return;
        case ActorTradeList:
            Withdraw(actorOffer, item);
            dirty = true;
            return;
        case PartnerBagList: ToPartnerTrade(item); return;
        case PartnerTradeList:
            Withdraw(partnerOffer, item);
            dirty = true;
            return;
        default: break; // a worn thing goes to the backpack, below
        }
    }
    if (from == DeadBodyList)
    {
        TakeFromPartner(item);
        return;
    }
    if (from == BagList && search)
    {
        ToDeadBodyBag(item);
        return;
    }
    if (from == BagList)
    {
        // CUIActorMenu::OnItemDbClick: food is eaten; what has a slot goes there; artefacts to the belt.
        if (item->info->kind == ItemKind::Eatable)
            Use(item);
        else if (item->info->slot != NO_SLOT)
            ToSlot(item, item->info->slot);
        else if (item->info->belt)
            ToBelt(item);
        return;
    }
    ToRuck(item);
}

void ActorMenu::ShowProperties(InventoryCellItem* cell)
{
    game::Item* item = cell ? cell->Item() : nullptr;
    if (!actor || !item || !Known(item) || !item->info || !properties || ListOf(cell->OwnerList()) == DeadBodyList || ListOf(cell->OwnerList()) == PartnerBagList ||
        ListOf(cell->OwnerList()) == PartnerTradeList)
        return;
    propertiesItem = item;
    properties->RemoveAll();
    const ItemInfo& info = *item->info;
    const bool inSlot = item->place == Place::Slot, onBelt = item->place == Place::Belt;
    // CUIActorMenu::ActivatePropertiesBox: the item's possible moves, use and drop.
    if (info.kind == ItemKind::Outfit)
        properties->AddItem(inSlot ? "st_undress_outfit" : "st_dress_outfit", inSlot ? INVENTORY_TO_BAG_ACTION : INVENTORY_TO_SLOT_ACTION);
    else if (info.kind == ItemKind::Helmet)
        properties->AddItem(inSlot ? "st_undress_helmet" : "st_dress_helmet", inSlot ? INVENTORY_TO_BAG_ACTION : INVENTORY_TO_SLOT_ACTION);
    else
    {
        if (!inSlot && info.slot != NO_SLOT && info.slot != NO_SLOT)
            properties->AddItem("st_move_to_slot", INVENTORY_TO_SLOT_ACTION);
        if (!onBelt && info.belt && actor->inventory.CanPutInBelt(item))
            properties->AddItem("st_move_on_belt", INVENTORY_TO_BELT_ACTION);
        if (inSlot || onBelt)
            properties->AddItem("st_move_to_bag", INVENTORY_TO_BAG_ACTION);
    }
    if (info.kind == ItemKind::Weapon && item->ammo > 0)
        properties->AddItem("st_unload_magazine", INVENTORY_UNLOAD_MAGAZINE);
    if (info.kind == ItemKind::Eatable)
    {
        const std::string& s = info.section;
        const char* use = (s == "vodka" || s == "energy_drink") ? "st_drink" : (s == "bread" || s == "kolbasa" || s == "conserva") ? "st_eat" : "st_use";
        properties->AddItem(use, INVENTORY_EAT_ACTION);
    }
    if (!info.questItem)
    {
        properties->AddItem("st_drop", INVENTORY_DROP_ACTION);
        if (cell->ChildsCount() > 0)
            properties->AddItem("st_drop_all", INVENTORY_DROP_ACTION, reinterpret_cast<void*>(33));
    }
    if (properties->Empty())
        return;
    PlayActionSound("properties");
    properties->ShowAt(GetAbsoluteRect(), UI().cursor);
}

void ActorMenu::OnProperty()
{
    game::Item* item = propertiesItem;
    propertiesItem = nullptr;
    if (!actor || !item || !actor->inventory.Find(item->id))
        return;
    switch (properties->ClickedTag())
    {
    case INVENTORY_TO_SLOT_ACTION: ToSlot(item, item->info->slot); break;
    case INVENTORY_TO_BELT_ACTION: ToBelt(item); break;
    case INVENTORY_TO_BAG_ACTION: ToRuck(item); break;
    case INVENTORY_EAT_ACTION: Use(item); break;
    case INVENTORY_DROP_ACTION: Drop(item, properties->ClickedData() != nullptr); break;
    case INVENTORY_UNLOAD_MAGAZINE:
        if (actor->Unload(item))
        {
            PlayActionSound("detach");
            dirty = true;
        }
        break;
    default: break;
    }
}

void ActorMenu::SendMessage(Window* sender, int msg, void* data)
{
    if (sender == exitButton && msg == BUTTON_CLICKED)
    {
        HideDialog();
        return;
    }
    if ((sender == buyButton || sender == sellButton) && msg == BUTTON_CLICKED)
    {
        // (Shadow of Chernobyl's one button makes the whole deal.)
        PerformTrade(sender == buyButton || socLayout, sender == sellButton || socLayout);
        return;
    }
    if (sender == takeAllButton && msg == BUTTON_CLICKED)
    {
        TakeAllFromPartner();
        return;
    }
    if (sender == properties && msg == PROPERTY_CLICKED)
    {
        OnProperty();
        return;
    }
    auto* cell = dynamic_cast<InventoryCellItem*>(sender);
    if (cell && !properties->IsShown())
    {
        switch (msg)
        {
        case DRAG_DROP_ITEM_DB_CLICK: OnItemDbClick(cell); return;
        case DRAG_DROP_ITEM_RBUTTON_CLICK: ShowProperties(cell); return;
        case DRAG_DROP_ITEM_SELECTED:
            for (DragDropList* l : lists)
                if (l)
                    for (CellItem* c : l->AllItems())
                        c->selected = c == cell;
            return;
        case DRAG_DROP_ITEM_FOCUSED_UPDATE:
            if (cell->Item() != focused)
            {
                focused = cell->Item();
                focusTime = HasUI() ? UI().timeMs : 0;
            }
            return;
        default: return; // an item's other events stop here
        }
    }
    if (cell)
        return;
    DialogWnd::SendMessage(sender, msg, data);
}

void ActorMenu::Show(bool show)
{
    if (show && !IsShown())
    {
        ApplyMode();
        UpdateContents();
        PlayActionSound("open");
    }
    else if (!show && IsShown())
    {
        if (DragDropList::DragItem())
            DragDropList::EndDrag();
        if (properties && properties->IsShown())
            properties->Hide();
        PlayActionSound("close");
    }
    DialogWnd::Show(show);
}

bool ActorMenu::OnMouseAction(float x, float y, int mouseAction)
{
    // An item being dragged follows the mouse; let go, it lands on the list under it.
    if (CellItem* dragged = DragDropList::DragItem())
    {
        // The lists of this mode only (the trash and their list lie over each other).
        std::vector<DragDropList*> candidates;
        for (DragDropList* l : lists)
            if (l && l->IsShown())
                candidates.push_back(l);
        DragDropList::UpdateDrag(candidates);
        if (mouseAction == WINDOW_LBUTTON_UP)
        {
            DragDropList* target = DragDropList::DragTarget();
            auto* cell = dynamic_cast<InventoryCellItem*>(dragged);
            DragDropList::EndDrag();
            if (cell && target)
                OnItemDrop(cell, target);
        }
        return true;
    }
    if (mouseAction == WINDOW_MOUSE_MOVE)
    {
        // The item under the cursor, for the description.
        bool over = false;
        for (DragDropList* l : lists)
            if (l && l->GetAbsoluteRect().In(UI().cursor))
                for (CellItem* c : l->AllItems())
                    if (c->GetParent() && c->GetAbsoluteRect().In(UI().cursor))
                        over = true;
        if (!over)
            focused = nullptr;
    }
    return DialogWnd::OnMouseAction(x, y, mouseAction);
}

bool ActorMenu::OnKeyboardAction(int dik, int keyboardAction)
{
    if (properties && properties->IsShown())
        return properties->OnKeyboardAction(dik, keyboardAction);
    if (keyboardAction == WINDOW_KEY_PRESSED)
    {
        // The inventory key or Escape closes it (CUIActorMenu::OnKeyboardAction).
        if (dik == KeyCodeFromName("kESCAPE") || (inventoryKey != 0 && dik == inventoryKey))
        {
            HideDialog();
            return true;
        }
    }
    return DialogWnd::OnKeyboardAction(dik, keyboardAction);
}

void ActorMenu::UpdateInfo()
{
    if (!actor)
        return;
    const std::string kg = Translate("st_kg");
    if (weight)
        weight->SetText(Format("%.1f %s", actor->inventory.TotalWeight(), kg));
    if (weightMax)
        weightMax->SetText(Format("(max %.1f %s)", actor->MaxCarryWeight(), kg));
    if (money)
        money->SetText(std::to_string(actor->money) + " " + Currency());
    if (search)
    {
        // UpdateDeadBodyBag: what their things weigh; the partner's character info.
        float total = 0.0f;
        for (const game::Item* i : search->Items())
            if (i)
                total += i->Weight();
        if (partnerWeight)
            partnerWeight->SetText(Format("%.1f %s", total, kg));
        if (partnerName)
            partnerName->SetText(Translate(search->name));
        if (partnerCommunity)
            partnerCommunity->SetText(Translate(search->community));
        if (partnerIcon && !search->icon.empty() && partnerIcon->GetStaticItem().Texture() != search->icon)
        {
            partnerIcon->InitTexture(search->icon);
            partnerIcon->SetStretchTexture(true);
        }
        if (partnerIcon)
            partnerIcon->SetTextureColor(partnerDeadColor);
    }
    if (trade)
    {
        UpdatePrices();
        float total = 0.0f;
        for (const game::Item* i : trade->Items())
            if (i && !Offered(partnerOffer, i))
                total += i->Weight();
        if (partnerWeight)
            partnerWeight->SetText(Format("%.1f %s", total, kg));
        if (partnerName)
            partnerName->SetText(Translate(trade->name));
        if (partnerCommunity)
            partnerCommunity->SetText(Translate(trade->community));
        if (partnerIcon && !trade->icon.empty() && partnerIcon->GetStaticItem().Texture() != trade->icon)
        {
            partnerIcon->InitTexture(trade->icon);
            partnerIcon->SetStretchTexture(true);
        }
        if (partnerIcon)
            partnerIcon->SetTextureColor(ColorArgb(255, 255, 255, 255));
    }
    if (name)
        name->SetText(Translate(actor->name));
    if (community)
        community->SetText(Translate(actor->community));
    if (icon && !actor->icon.empty() && icon->GetStaticItem().Texture() != actor->icon)
    {
        icon->InitTexture(actor->icon);
        icon->SetStretchTexture(true);
    }
    const Inventory& inv = actor->inventory;
    const game::Item* slotItems[4] = {inv.ItemFromSlot(INV_SLOT_2), inv.ItemFromSlot(INV_SLOT_3), inv.ItemFromSlot(OUTFIT_SLOT), inv.ItemFromSlot(HELMET_SLOT)};
    for (std::size_t i = 0; i < slotConditions.size(); ++i)
        if (slotConditions[i])
        {
            slotConditions[i]->Show(slotItems[i] != nullptr);
            if (slotItems[i])
                slotConditions[i]->SetProgressPos(slotItems[i]->condition);
        }
    for (std::size_t i = 0; i < quickTexts.size(); ++i)
        if (quickTexts[i])
        {
            std::string key = Translate("quick_use_str_" + std::to_string(i + 1)).substr(0, 3);
            if (key.size() == 3 && key[2] == ',')
                key.resize(2);
            quickTexts[i]->SetText(key);
        }

    // ui_actor_state_wnd::UpdateActorInfo.
    const ActorCondition& c = actor->condition;
    if (healthState)
        healthState->SetProgressPos(std::floor(c.health * 55.0f) / 55.0f);
    auto levels = [](std::array<Static*, 3>& icons, float v) {
        const int level = v <= 0.0001f ? 0 : v < 0.35f ? 1 : v < 0.7f ? 2 : 3;
        for (int i = 0; i < 3; ++i)
            if (icons[static_cast<std::size_t>(i)])
                icons[static_cast<std::size_t>(i)]->Show(level == i + 1);
    };
    levels(bleedingIcons, c.bleeding);
    levels(radiationIcons, c.radiation);
    const game::Item* outfit = inv.ItemFromSlot(OUTFIT_SLOT);
    const game::Item* helmet = inv.ItemFromSlot(HELMET_SLOT);
    auto protection = [&](const char* outfitProp, const char* artefactProp) {
        float v = 0.0f;
        for (const game::Item* i : {outfit, helmet})
            if (i && i->info)
                v += i->info->Property(outfitProp);
        return v + actor->BeltProperty(artefactProp);
    };
    const ItemCatalogue* cat = inv.Catalogue();
    auto maxPower = [&](const char* line, float def) { return cat ? cat->Float("actor_condition", line, def) : def; };
    const float values[8][2] = {
        {protection("radiation_protection", "radiation_immunity") + c.BoostValue("radiation_protection"), maxPower("radio_zone_max_power", 0.03f)},
        {protection("chemical_burn_protection", "chemical_burn_immunity") + c.BoostValue("chemburn_protection"), maxPower("acid_zone_max_power", 0.2f)},
        {protection("shock_protection", "shock_immunity"), maxPower("electra_zone_max_power", 0.8f)},
        {protection("burn_protection", "burn_immunity"), maxPower("fire_zone_max_power", 0.2f)},
        {protection("telepatic_protection", "telepatic_immunity") + c.BoostValue("telepat_protection"), maxPower("psi_zone_max_power", 0.1f)},
        {protection("wound_protection", "wound_immunity"), maxPower("max_wound_protection", 0.5f)},
        {protection("fire_wound_protection", "fire_wound_immunity"), maxPower("max_fire_wound_protection", 1.45f)},
        {c.power, 1.0f},
    };
    for (std::size_t i = 0; i < sensors.size(); ++i)
    {
        const float v = values[i][1] > 0.0f ? std::clamp(values[i][0] / values[i][1], 0.0f, 1.0f) : 0.0f;
        if (sensors[i].progress)
            sensors[i].progress->SetProgressPos(std::floor(v * 31.0f) / 31.0f);
        if (sensors[i].icon)
            sensors[i].icon->SetText(std::to_string(static_cast<int>(std::lround(v * sensors[i].magnitude))));
    }
}

void ActorMenu::Update()
{
    if (dirty)
        UpdateContents();
    else
        UpdateInfo();
    // The slots light up for an item dragged that can go in them.
    const auto* dragged = dynamic_cast<const InventoryCellItem*>(DragDropList::DragItem());
    const game::Item* item = dragged ? dragged->Item() : nullptr;
    auto fits = [&](ListId id) {
        if (!item || !item->info || !actor)
            return false;
        switch (id)
        {
        case PistolList: return item->info->slot == INV_SLOT_2;
        case AutomaticList: return item->info->slot == INV_SLOT_3;
        case OutfitList: return item->info->slot == OUTFIT_SLOT;
        case HelmetList: return item->info->slot == HELMET_SLOT;
        case DetectorList: return item->info->slot == DETECTOR_SLOT;
        case BeltList: return item->info->belt && actor->inventory.BeltWidth() > 0;
        case QuickList: return item->info->kind == ItemKind::Eatable;
        default: return false;
        }
    };
    for (std::size_t i = 0; i < lists.size(); ++i)
        if (lists[i] && lists[i]->highlighter)
            lists[i]->highlighter->Show(fits(static_cast<ListId>(i)));
    DialogWnd::Update();

    // The description, once the mouse rested on an item.
    if (itemInfo)
    {
        const bool show = focused && !DragDropList::DragItem() && !(properties && properties->IsShown()) && HasUI() &&
                          UI().timeMs - focusTime > static_cast<std::uint32_t>(itemInfo->delayMs) && actor &&
                          (PartnerHas(focused) || actor->inventory.Find(focused->id) == focused);
        if (show && !itemInfo->IsShown())
        {
            itemInfo->SetItem(focused, actor);
            // Next to the cursor, inside the screen (fit_in_rect).
            Vec2 pos(UI().cursor.x + 20.0f, UI().cursor.y + 20.0f);
            if (pos.x + itemInfo->GetWidth() > kBaseWidth)
                pos.x = UI().cursor.x - itemInfo->GetWidth() - 10.0f;
            if (pos.y + itemInfo->GetHeight() > kBaseHeight)
                pos.y = std::max(0.0f, kBaseHeight - itemInfo->GetHeight());
            itemInfo->SetWndPos(pos);
            itemInfo->Show(true);
        }
        else if (!show && itemInfo->IsShown())
            itemInfo->Show(false);
    }
}

void ActorMenu::Draw()
{
    DialogWnd::Draw();
    DragDropList::DrawDragItem();
    if (itemInfo && itemInfo->IsShown())
        itemInfo->Draw();
}
} // namespace noolith::ui
