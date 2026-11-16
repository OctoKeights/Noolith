#include "NoolithData/Ui/UiMainMenu.h"

#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>

namespace noolith::ui
{
namespace
{
constexpr float kPi = 3.14159265f;
constexpr int DIK_UP = 0xC8, DIK_DOWN = 0xD0, DIK_RETURN = 0x1C, DIK_NUMPADENTER = 0x9C, DIK_ESCAPE = 0x01, DIK_SPACE = 0x39;
} // namespace

// --- MMShniaga ---------------------------------------------------------------------------------

MMShniaga::MMShniaga() : Window("CUIMMShniaga")
{
    view = new ScrollView("buttons_region");
    view->SetAutoDelete(true);
    AttachChild(view);
    shniaga = new Static("shniaga");
    shniaga->SetAutoDelete(true);
    AttachChild(shniaga);
    magnifier = new Static("magnifire");
    magnifier->SetAutoDelete(true);
    shniaga->AttachChild(magnifier);
}

MMShniaga::~MMShniaga()
{
    // The view shows the current page's entries without owning them: it lets go of them first,
    // then every page's entries go.
    if (view)
        view->Clear();
    for (std::vector<Static*>* list : {&buttons, &buttonsNew, &buttonsNewNetwork})
    {
        for (Static* s : *list)
            delete s;
        list->clear();
    }
}

void MMShniaga::InitShniaga(const XmlReader& xml, const std::string& path, const MenuGameState& state)
{
    XmlInit::InitWindow(xml, path, 0, this);
    XmlInit::InitStatic(xml, path + ":shniaga:magnifire", 0, magnifier);
    magPos = magnifier->GetWndPos().x;
    // The magnifier is a distortion map X-Ray draws through a post-process pass; without that
    // pass it stays unseen (as X-Ray with the pass off) and only marks where a click selects.
    magnifier->SetVisible(false);
    XmlInit::InitStatic(xml, path + ":shniaga", 0, shniaga);
    // The static init attached the magnifier's node as an auto static? No: it's a named child,
    // so it stays the one we made. The optional wheels and gratings:
    const struct
    {
        const char* node;
        Static** target;
    } extras[] = {{":shniaga:left_anim", &anims[0]}, {":shniaga:right_anim", &anims[1]}, {":shniaga:left_grating", &gratings[0]}, {":shniaga:right_grating", &gratings[1]}};
    for (const auto& e : extras)
    {
        if (!xml.NodeExist(path + e.node))
            continue;
        Static* s = new Static(e.node + 9);
        s->SetAutoDelete(true);
        shniaga->AttachChild(s);
        XmlInit::InitStatic(xml, path + e.node, 0, s);
        *e.target = s;
    }
    XmlInit::InitScrollView(xml, path + ":buttons_region", 0, view);
    offset = xml.ReadFlt(path + ":shniaga:magnifire:y_offset", 0, 0.0f);

    if (!state.levelLoaded)
    {
        CreateList(buttons, xml, state.lastSaveValid ? "menu_main_last_save" : "menu_main");
        CreateList(buttonsNew, xml, "menu_new_game");
    }
    else if (state.singlePlayer)
    {
        CreateList(buttons, xml, state.actorAlive ? "menu_main_single" : "menu_main_single_dead");
    }
    else
    {
        CreateList(buttons, xml, "menu_main_mm");
    }
    CreateList(buttonsNewNetwork, xml, "menu_network_game", false);
    ShowMain();

    // menu_sound
    music.clear();
    if (const XmlNode* sound = xml.NavigateToNode("menu_sound", 0))
    {
        randomMusic = xml.ReadAttribInt(sound, "random", 0) != 0;
        for (const auto& c : sound->children)
        {
            if (c->name == "menu_music" && !c->text.empty())
                music.push_back(c->text);
            else if (c->name == "whell_sound")
                wheelSound = c->text;
            else if (c->name == "whell_click")
                wheelClick = c->text;
        }
        if (HasUI())
        {
            UI().menuMusic = music;
            UI().menuMusicRandom = randomMusic;
        }
    }
}

void MMShniaga::CreateList(std::vector<Static*>& list, const XmlReader& xml, const std::string& path, bool required)
{
    for (Static* s : list)
    {
        // (The entry the slider is on may be one of these, of a page since left: it is gone.)
        if (s == selected)
            selected = nullptr;
        if (!s->GetParent())
            delete s;
    }
    list.clear();
    float buttonHeight = xml.ReadAttribFlt("button", 0, "h");
    const float btnHeight = xml.ReadAttribFlt(path, 0, "btn_height");
    if (buttonHeight == 0.0f && btnHeight > buttonHeight)
        buttonHeight = btnHeight;
    Color color;
    const Font* font;
    XmlInit::InitFont(xml, path, 0, color, font);
    if (!font || !xml.NodeExist(path))
    {
        if (required && HasUI())
            UI().Warn("main menu: no " + path + " list in " + xml.FileName());
        return;
    }
    const int count = xml.GetNodesNum(path, 0, "btn");
    const XmlNode* listNode = xml.NavigateToNode(path, 0);
    for (int i = 0; i < count; ++i)
    {
        const XmlNode* btn = listNode->Child("btn", i);
        Static* st = new Static("Button");
        st->SetWndPos(Vec2(0.0f, 0.0f));
        st->SetWndSize(Vec2(view->GetDesiredChildWidth(), buttonHeight));
        st->SetFont(font);
        st->SetTextComplexMode(false);
        st->SetTextST(xml.ReadAttrib(btn, "caption"));
        st->SetTextColor(color);
        st->SetTextAlignment(TextAlign::Center);
        st->SetVTextAlignment(VTextAlign::Center);
        st->SetWindowName(xml.ReadAttrib(btn, "name"));
        st->SetMessageTarget(this);
        list.push_back(st);
    }
}

std::vector<Static*>* MMShniaga::PageButtons()
{
    switch (page)
    {
    case epi_main: return &buttons;
    case epi_new_game: return &buttonsNew;
    case epi_new_network_game: return &buttonsNewNetwork;
    default: return nullptr;
    }
}

void MMShniaga::SetPage(PageId pageId, const std::string& xmlFile, const std::string& xmlPath)
{
    std::vector<Static*>* list = nullptr;
    switch (pageId)
    {
    case epi_main: list = &buttons; break;
    case epi_new_game: list = &buttonsNew; break;
    case epi_new_network_game: list = &buttonsNewNetwork; break;
    default: return;
    }
    if (page == pageId)
        view->Clear();
    XmlReader xml;
    if (HasUI() && UI().LoadXml(xml, xmlFile))
        CreateList(*list, xml, xmlPath);
}

void MMShniaga::ShowPage(PageId pageId)
{
    switch (pageId)
    {
    case epi_main: ShowMain(); break;
    case epi_new_game: ShowNewGame(); break;
    case epi_new_network_game: ShowNetworkGame(); break;
    default: break;
    }
}

void MMShniaga::ShowMain()
{
    page = epi_main;
    view->Clear();
    for (Static* b : buttons)
        view->AddWindow(b, false);
    if (!buttons.empty())
        SelectBtn(0);
}

void MMShniaga::ShowNewGame()
{
    page = epi_new_game;
    view->Clear();
    for (Static* b : buttonsNew)
        view->AddWindow(b, false);
    if (!buttonsNew.empty())
        SelectBtn(0);
}

void MMShniaga::ShowNetworkGame()
{
    page = epi_new_network_game;
    view->Clear();
    for (Static* b : buttonsNewNetwork)
        view->AddWindow(b, false);
    if (!buttonsNewNetwork.empty())
        SelectBtn(0);
}

bool MMShniaga::IsButton(const Window* w) const
{
    for (const std::vector<Static*>* list : {&buttons, &buttonsNew, &buttonsNewNetwork})
        for (const Static* s : *list)
            if (s == w)
                return true;
    return false;
}

Window* MMShniaga::SelectedButton() const { return selected; }

void MMShniaga::SendMessage(Window* sender, int msg, void* data)
{
    Window::SendMessage(sender, msg, data);
    if (IsButton(sender) && msg == WINDOW_FOCUS_RECEIVED)
        SelectBtn(sender);
}

void MMShniaga::SelectBtn(int index)
{
    view->Update();
    std::vector<Static*>* list = PageButtons();
    if (!list || index < 0 || index >= static_cast<int>(list->size()))
        return;
    selected = (*list)[index];
    selectedIndex = index;
    // E_Begin: the slide starts.
    if (HasUI() && UI().playSound && !wheelSound.empty())
        UI().playSound(wheelSound);
    startTime = HasUI() ? UI().timeMs : 0;
    origin = shniaga->GetWndPos().y;
    destination = selected->GetWndPos().y - magnifier->GetWndPos().y + offset;
    const float height = std::max(2.0f, GetHeight());
    runTime = static_cast<std::uint32_t>((std::log(1.0f + std::fabs(origin - destination)) / std::log(height)) * 300.0f);
    if (runTime < 100)
        runTime = 100;
    soundFinalized = false;
    movingStopped = false;
}

void MMShniaga::SelectBtn(Window* button)
{
    std::vector<Static*>* list = PageButtons();
    if (!list)
        return;
    for (std::size_t i = 0; i < list->size(); ++i)
        if ((*list)[i] == button)
        {
            SelectBtn(static_cast<int>(i));
            return;
        }
}

float MMShniaga::Pos(float x1, float x2, std::uint32_t t) const
{
    float x = 1.0f;
    if (t <= runTime && runTime > 0)
        x = std::log(1.0f + (static_cast<float>(t) * 10.0f) / static_cast<float>(runTime)) / std::log(11.0f);
    x *= std::fabs(x2 - x1);
    return x2 - x1 < 0.0f ? x1 - x : x1 + x;
}

void MMShniaga::Update()
{
    const std::uint32_t now = HasUI() ? UI().timeMs : 0;
    if (!movingStopped)
    {
        if (now - startTime <= runTime)
        {
            Vec2 pos = shniaga->GetWndPos();
            if (anims[0])
            {
                const float l = 2.0f * kPi * anims[0]->GetHeight() / 2.0f;
                const float n = std::floor(pos.y / l);
                const float a = 2.0f * kPi * (pos.y - l * n) / l;
                anims[0]->SetHeading(-a);
                if (anims[1])
                    anims[1]->SetHeading(a);
            }
            pos.y = Pos(origin, destination, now - startTime);
            shniaga->SetWndPos(pos);
        }
        else
        {
            // E_Stop
            Vec2 pos = shniaga->GetWndPos();
            pos.y = destination;
            shniaga->SetWndPos(pos);
            movingStopped = true;
        }
        if (!soundFinalized && now - startTime >= runTime * 9 / 10)
        {
            if (HasUI() && UI().playSound && !wheelClick.empty())
                UI().playSound(wheelClick);
            soundFinalized = true;
        }
    }
    Window::Update();
}

void MMShniaga::Draw() { Window::Draw(); }

void MMShniaga::OnBtnClick()
{
    if (!selected)
        return;
    const std::string& name = selected->WindowName();
    if (name == "btn_new_game")
        ShowNewGame();
    else if (name == "btn_new_back")
        ShowMain();
    else if (Window* target = GetMessageTarget())
        target->SendMessage(selected, BUTTON_CLICKED);
}

bool MMShniaga::OnMouseAction(float x, float y, int mouseAction)
{
    if (mouseAction == WINDOW_LBUTTON_DOWN && HasUI() && magnifier->GetAbsoluteRect().In(UI().cursor))
        OnBtnClick();
    return Window::OnMouseAction(x, y, mouseAction);
}

bool MMShniaga::OnKeyboardAction(int dik, int keyboardAction)
{
    if (Window::OnKeyboardAction(dik, keyboardAction))
        return true;
    auto bound = [&](const char* action, int fallback) {
        if (isBinded && isBinded(action, dik))
            return true;
        return dik == fallback;
    };
    const bool back = bound("kQUIT", DIK_ESCAPE) || bound("kUI_BACK", 0);
    const bool accept = bound("kUI_ACCEPT", DIK_RETURN) || dik == DIK_NUMPADENTER || bound("kENTER", 0);
    const bool up = bound("kUI_MOVE_UP", DIK_UP) || bound("kUP", 0);
    const bool down = bound("kUI_MOVE_DOWN", DIK_DOWN) || bound("kDOWN", 0);
    if (keyboardAction == WINDOW_KEY_PRESSED)
    {
        if (accept)
        {
            OnBtnClick();
            return true;
        }
        if (back)
        {
            if (page != epi_main)
            {
                ShowMain();
                return true;
            }
            return false;
        }
        if (up || down)
        {
            // A press moves too (X-Ray gets a hold in the same frame); holds repeat.
            std::vector<Static*>* list = PageButtons();
            if (list && !list->empty() && movingStopped)
            {
                const int n = static_cast<int>(list->size());
                SelectBtn(up ? (selectedIndex + n - 1) % n : (selectedIndex + 1) % n);
            }
            return true;
        }
    }
    else if (keyboardAction == WINDOW_KEY_HOLD && (up || down))
    {
        std::vector<Static*>* list = PageButtons();
        if (list && !list->empty() && movingStopped)
        {
            const int n = static_cast<int>(list->size());
            SelectBtn(up ? (selectedIndex + n - 1) % n : (selectedIndex + 1) % n);
        }
        return true;
    }
    return false;
}

void MMShniaga::SetVisibleMagnifier(bool visible)
{
    magnifierVisible = visible;
    Vec2 pos = magnifier->GetWndPos();
    pos.x = visible ? magPos : 1025.0f;
    magnifier->SetWndPos(pos);
}

// --- MainMenu ----------------------------------------------------------------------------------

MainMenu::MainMenu() = default;

MainMenu::~MainMenu()
{
    CleanInternals();
}

void MainMenu::CleanInternals()
{
    if (startDialog)
    {
        if (startDialog->IsShown())
            startDialog->HideDialog();
        if (destroyStartDialog)
            destroyStartDialog(startDialog);
        startDialog = nullptr;
    }
}

bool MainMenu::ReloadUI()
{
    CleanInternals();
    if (!createStartDialog)
        return false;
    startDialog = createStartDialog();
    if (!startDialog)
        return false;
    startDialog->workInPause = true;
    startDialog->SetHolder(this);
    startDialog->ShowDialog(true);
    return true;
}

void MainMenu::Activate(bool activate)
{
    if (activate == active)
        return;
    if (activate)
    {
        SetCurrentDialogHolder(this);
        active = true;
        if (!ReloadUI())
            active = false;
    }
    else
    {
        active = false;
        CleanInternals();
        if (CurrentDialogHolder() == this)
            SetCurrentDialogHolder(nullptr);
        if (HasUI())
            UI().cursorVisible = false;
    }
}

void MainMenu::OnFrame()
{
    if (!active)
        return;
    DialogHolder::OnFrame();
    if (needReload)
    {
        needReload = false;
        ReloadUI();
        NotifyReloaded();
    }
}

void MainMenu::OnRender()
{
    if (!active)
        return;
    DoRenderDialogs();
}

void MainMenu::NotifyReloaded()
{
    if (startDialog)
        startDialog->SendMessage(startDialog, MAIN_MENU_RELOADED);
}
} // namespace noolith::ui
