#pragma once

// The main menu (OpenXRay xrGame/MainMenu, xrGame/ui/UIMMShniaga): the sliding list of entries
// with its magnifier (CUIMMShniaga), and the menu itself (CMainMenu): a dialog holder whose
// start dialog is the scripts' main_menu class, active until "main_menu off".

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"

#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith::ui
{
/** What the shniaga asks about the game's state to pick its entries. */
struct MenuGameState
{
    bool levelLoaded = false;     // a level is running (Return to game / Save)
    bool actorAlive = true;       // in a level: the actor lives
    bool singlePlayer = true;
    bool lastSaveValid = false;   // a last saved game exists (menu_main_last_save)
};

/** CUIMMShniaga: the main menu's entries on a scrolling strip, the slider with its magnifier. */
class MMShniaga : public Window
{
public:
    enum PageId
    {
        epi_main = 0,
        epi_new_game = 1,
        epi_new_network_game = 2,
        epi_none = 3
    };

    NOOLITH_DATA_API MMShniaga();
    NOOLITH_DATA_API ~MMShniaga() override;

    NOOLITH_DATA_API void InitShniaga(const XmlReader& xml, const std::string& path, const MenuGameState& state);
    NOOLITH_DATA_API void SetPage(PageId page, const std::string& xmlFile, const std::string& xmlPath);
    NOOLITH_DATA_API void ShowPage(PageId page);
    NOOLITH_DATA_API void SetVisibleMagnifier(bool visible);
    PageId GetPage() const { return page; }
    NOOLITH_DATA_API Window* SelectedButton() const;

    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;

    /** The menu music ("music\menu") and the wheel sounds, for the host to play. */
    std::vector<std::string> music;
    bool randomMusic = false;
    std::string wheelSound;
    std::string wheelClick;
    /** Keys: quit (back) and the UI move/accept actions, from the host's bindings. */
    std::function<bool(const std::string& action, int dik)> isBinded;

private:
    void CreateList(std::vector<Static*>& list, const XmlReader& xml, const std::string& path, bool required = true);
    void ShowMain();
    void ShowNewGame();
    void ShowNetworkGame();
    void SelectBtn(int index);
    void SelectBtn(Window* button);
    bool IsButton(const Window* w) const;
    void OnBtnClick();
    float Pos(float x1, float x2, std::uint32_t t) const;
    std::vector<Static*>* PageButtons();

    ScrollView* view = nullptr;
    Static* shniaga = nullptr;
    Static* magnifier = nullptr;
    Static* anims[2] = {nullptr, nullptr};
    Static* gratings[2] = {nullptr, nullptr};
    std::vector<Static*> buttons, buttonsNew, buttonsNewNetwork;
    PageId page = epi_none;
    Static* selected = nullptr;
    int selectedIndex = 0;
    float magPos = 0.0f;
    float offset = 0.0f;
    float origin = 0.0f, destination = 0.0f;
    std::uint32_t startTime = 0, runTime = 0;
    bool movingStopped = true;
    bool soundFinalized = true;
    bool magnifierVisible = true;
};

/**
 * CMainMenu: owns the dialogs of the menu. The start dialog comes from the host (the scripts'
 * main_menu class); Activate(true) shows it, Activate(false) hides it and hands the frame back
 * to the game. The host calls OnFrame and OnRender each frame and feeds input through the holder.
 */
class MainMenu : public DialogHolder
{
public:
    NOOLITH_DATA_API MainMenu();
    NOOLITH_DATA_API ~MainMenu() override;

    /** Makes the start dialog (a new one each activation, as ReloadUI); null when the scripts can't. */
    std::function<DialogWnd*()> createStartDialog;
    /** Frees a start dialog made above (the script side owns it). */
    std::function<void(DialogWnd*)> destroyStartDialog;

    NOOLITH_DATA_API void Activate(bool activate);
    bool IsActive() const { return active; }
    NOOLITH_DATA_API bool ReloadUI();
    NOOLITH_DATA_API void OnFrame();
    NOOLITH_DATA_API void OnRender();
    bool IgnorePause() const override { return true; }
    DialogWnd* StartDialog() const { return startDialog; }
    /** MAIN_MENU_RELOADED to the start dialog after a reload (video restart). */
    NOOLITH_DATA_API void NotifyReloaded();
    std::string version = "1.6.02";

private:
    void CleanInternals();

    DialogWnd* startDialog = nullptr;
    bool active = false;
    bool needReload = false;
};
} // namespace noolith::ui
