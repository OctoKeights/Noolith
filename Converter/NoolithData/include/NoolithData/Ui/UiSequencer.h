#pragma once

// The game's sequences (OpenXRay xrGame/ui/UIGameTutorial: CUISequencer with its simple and video
// items; game_tutorials.xml): the intro and ending films and slides, the credits, the first
// tips on the screen. A sequence is a list of items played one after another; a simple item
// shows statics for their times with a sound and can wait for a key, a video item plays a film
// with its sound. Plain C++, no Unreal: the host plays the sounds and the films' pictures, runs
// the script functions the items name, and pauses the game when asked.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiWindow.h"

#include <deque>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith::ui
{
class KeyBindings;
class XmlReader;

class Sequencer
{
public:
    struct Host
    {
        /** A script function an item names ("xr_effects.something"): run it. */
        std::function<void(const std::string& function)> call;
        /** function_check_start: false skips the item. */
        std::function<bool(const std::string& function)> check;
        /** function_on_frame, with how far the item is (0..1). */
        std::function<void(const std::string& function, float factor)> frame;
        /** Plays a 2D sound (a film's may be "<name>_l" and "<name>_r"); its length in seconds, 0 if it isn't there. */
        std::function<float(const std::string& sound)> playSound;
        std::function<void(const std::string& sound)> stopSound;
        /** A film's length in seconds by its texture's name, 0 if it can't be played. */
        std::function<float(const std::string& texture)> videoLength;
        /** The game's pause, on or off, while an item asks for it. */
        std::function<void(bool paused)> pause;
        std::function<bool()> paused;
        /** A simple item's pda_section ("pda_map", "pda_tasks", ...): the PDA opens there; empty closes it. */
        std::function<void(const std::string& section)> showPda;
        /** The game's windows are over the screen (the item's own window hides under them). */
        std::function<bool()> gameWindowShown;
    };

    NOOLITH_DATA_API Sequencer();
    NOOLITH_DATA_API ~Sequencer();

    Host host;
    const KeyBindings* bindings = nullptr;

    /** CUISequencer::Start: false if game_tutorials.xml has no such sequence. */
    NOOLITH_DATA_API bool Start(const std::string& name, float now);
    /** CUISequencer::Stop: the item stops (or, with play_each_item, the next starts). */
    NOOLITH_DATA_API void Stop();
    NOOLITH_DATA_API void Next();
    NOOLITH_DATA_API void OnFrame(float now);
    NOOLITH_DATA_API void Draw();
    /**
     * A key or mouse button pressed. True if the sequence takes it (it grabs the input, or the
     * key stopped it); false if the game gets it too.
     */
    NOOLITH_DATA_API bool OnKeyPress(int dik);
    /** Other input (releases, the mouse): true while the item grabs the input. */
    NOOLITH_DATA_API bool GrabsInput() const;

    bool IsActive() const { return active; }
    bool Persistent() const { return persistent; }
    bool OverMainMenu() const { return overMainMenu; }
    const std::string& Name() const { return name; }
    Window* MainWnd() const { return window.get(); }
    /** The film playing now (its texture), empty for none, and how long it has played. */
    NOOLITH_DATA_API std::string PlayingVideo() const;
    NOOLITH_DATA_API float PlayingVideoTime() const;
    std::size_t ItemsLeft() const { return items.size(); }

    class Item;

private:
    Item* NextItem();
    void Destroy();

    std::unique_ptr<Window> window;
    std::deque<std::unique_ptr<Item>> items;
    std::string name, globalSound, startFunction, stopFunction;
    bool active = false, persistent = false, playEachItem = false, overMainMenu = false;
    bool needPauseOn = false, needPauseOff = false, storedPause = false;
    float time = 0.0f;
    friend class Item;
    friend class SimpleItem;
    friend class VideoItem;
};
} // namespace noolith::ui
