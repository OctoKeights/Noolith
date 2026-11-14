#include "NoolithData/Ui/UiSequencer.h"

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
bool IsOn(const std::string& s, const char* word)
{
    if (s.size() != std::char_traits<char>::length(word))
        return false;
    for (std::size_t i = 0; i < s.size(); ++i)
        if (std::tolower(static_cast<unsigned char>(s[i])) != word[i])
            return false;
    return true;
}

std::string ReadChild(const XmlReader& xml, const XmlNode* node, const char* tag, int index, const std::string& fallback)
{
    const XmlNode* child = node ? node->Child(tag, index) : nullptr;
    return child ? xml.Read(child, fallback) : fallback;
}
} // namespace

// CUISequenceItem
class Sequencer::Item
{
public:
    explicit Item(Sequencer* o) : owner(o) {}
    virtual ~Item() = default;

    virtual void Load(const XmlReader& xml, const XmlNode* node)
    {
        for (int i = 0, n = node->ChildCount("disabled_key"); i < n; ++i)
            disabledActions.push_back(ReadChild(xml, node, "disabled_key", i, ""));
        for (int i = 0, n = node->ChildCount("function_on_start"); i < n; ++i)
            startFunctions.push_back(ReadChild(xml, node, "function_on_start", i, ""));
        for (int i = 0, n = node->ChildCount("function_on_stop"); i < n; ++i)
            stopFunctions.push_back(ReadChild(xml, node, "function_on_stop", i, ""));
        checkFunction = ReadChild(xml, node, "function_check_start", 0, "");
        frameFunction = ReadChild(xml, node, "function_on_frame", 0, "");
        const std::string pause = ReadChild(xml, node, "pause_state", 0, "ignore");
        needPauseOn = IsOn(pause, "on");
        needPauseOff = IsOn(pause, "off");
    }
    virtual void Start()
    {
        for (const std::string& f : startFunctions)
            if (!f.empty() && owner->host.call)
                owner->host.call(f);
        storedPause = owner->host.paused ? owner->host.paused() : false;
        if (owner->host.pause && needPauseOn && !storedPause)
            owner->host.pause(true);
        if (owner->host.pause && needPauseOff && storedPause)
            owner->host.pause(false);
    }
    /** False if the item can't be left yet. */
    virtual bool Stop(bool force = false) = 0;
    virtual void Update()
    {
        if (!frameFunction.empty() && owner->host.frame)
            owner->host.frame(frameFunction, Factor());
    }
    virtual void OnKeyPress(int dik) = 0;
    virtual bool IsPlaying() const = 0;
    virtual float Factor() const { return 1.0f; }
    virtual std::string Video() const { return {}; }
    virtual float VideoTime() const { return 0.0f; }

    bool AllowKey(int dik) const
    {
        const std::string action = owner->bindings ? owner->bindings->BindOfKey(dik) : std::string();
        return std::find(disabledActions.begin(), disabledActions.end(), action) == disabledActions.end();
    }
    bool grabInput = true;
    std::string checkFunction;

protected:
    void Stopped()
    {
        if (owner->host.pause && needPauseOn && !storedPause)
            owner->host.pause(false);
        if (owner->host.pause && needPauseOff && storedPause)
            owner->host.pause(true);
        for (const std::string& f : stopFunctions)
            if (!f.empty() && owner->host.call)
                owner->host.call(f);
    }
    Sequencer* owner;
    std::vector<std::string> disabledActions, startFunctions, stopFunctions;
    std::string frameFunction;
    bool needPauseOn = false, needPauseOff = false, storedPause = false, canBeStopped = true;
};

// CUISequenceSimpleItem
class SimpleItem : public Sequencer::Item
{
public:
    using Item::Item;
    ~SimpleItem() override
    {
        if (!sound.empty() && soundPlaying && owner->host.stopSound)
            owner->host.stopSound(sound);
        if (wnd && wnd->GetParent())
            wnd->GetParent()->DetachChild(wnd.get());
    }

    void Load(const XmlReader& xml, const XmlNode* node) override
    {
        Item::Load(xml, node);
        sound = ReadChild(xml, node, "sound", 0, "");
        if (const XmlNode* length = node->Child("length_sec"))
            timeLength = xml.ReadFlt(length, 0.0f);
        pdaSection = ReadChild(xml, node, "pda_section", 0, "");
        // guard_key: the item waits for that action's key ("any": for any key).
        guard = ReadChild(xml, node, "guard_key", 0, "");
        canBeStopped = guard.empty();
        const std::string grab = ReadChild(xml, node, "grab_input", 0, "on");
        grabInput = IsOn(grab, "on") || grab == "1";
        for (int i = 0, n = node->ChildCount("action"); i < n; ++i)
        {
            const XmlNode* a = node->Child("action", i);
            Action action;
            action.id = xml.ReadAttrib(a, "id");
            action.finalize = xml.ReadAttribInt(a, "finalize", 0) != 0;
            action.function = xml.Read(a, "");
            actions.push_back(std::move(action));
        }

        wnd = std::make_unique<Window>();
        wnd->SetWindowName("Window");
        const XmlNode* stored = xml.LocalRoot();
        const_cast<XmlReader&>(xml).SetLocalRoot(node);
        XmlInit::InitWindow(xml, "main_wnd", 0, wnd.get(), false);
        const XmlNode* mainWnd = node->Child("main_wnd");
        for (int i = 0, n = mainWnd ? mainWnd->ChildCount("auto_static") : 0; i < n; ++i)
        {
            char windowName[64];
            std::snprintf(windowName, sizeof(windowName), "auto_static_%d", i);
            Static* st = dynamic_cast<Static*>(wnd->FindChild(windowName));
            if (!st)
                continue;
            const XmlNode* a = mainWnd->Child("auto_static", i);
            SubItem sub;
            sub.wnd = st;
            sub.start = xml.ReadAttribFlt(a, "start_time", 0.0f);
            sub.length = xml.ReadAttribFlt(a, "length_sec", 0.0f);
            st->SetTextComplexMode(true);
            st->Show(false);
            subItems.push_back(sub);
        }
        const_cast<XmlReader&>(xml).SetLocalRoot(stored);
    }

    void Start() override
    {
        timeStart = -1.0f;
        Item::Start();
        if (owner->MainWnd())
            owner->MainWnd()->AttachChild(wnd.get());
        if (!sound.empty() && owner->host.playSound)
        {
            owner->host.playSound(sound);
            soundPlaying = true;
        }
        if (owner->host.showPda)
        {
            owner->host.showPda(pdaSection);
            pdaOpened = !pdaSection.empty();
        }
    }

    bool Stop(bool force) override
    {
        if (!canBeStopped && !force)
            return false;
        if (wnd->GetParent())
            wnd->GetParent()->DetachChild(wnd.get());
        if (soundPlaying && owner->host.stopSound)
            owner->host.stopSound(sound);
        soundPlaying = false;
        if (pdaOpened && owner->host.showPda)
            owner->host.showPda("");
        pdaOpened = false;
        Stopped();
        return true;
    }

    void Update() override
    {
        // (X-Ray starts the item's clock at its first frame drawn.)
        if (timeStart < 0.0f)
            timeStart = owner->time;
        Item::Update();
        const float now = owner->time;
        for (SubItem& s : subItems)
        {
            const bool playing = now > timeStart + s.start - 1e-5f && now < timeStart + s.start + s.length + 1e-5f;
            if (playing != s.visible)
            {
                s.wnd->Show(playing);
                s.visible = playing;
            }
        }
        if (pdaSection.empty() && owner->host.gameWindowShown)
            wnd->Show(!owner->host.gameWindowShown());
    }

    void OnKeyPress(int dik) override
    {
        if (!canBeStopped && (guard == "any" || !owner->bindings || owner->bindings->IsBinded(guard, dik)))
            canBeStopped = true;
        for (const Action& a : actions)
            if (owner->bindings && owner->bindings->IsBinded(a.id, dik))
            {
                if (!a.function.empty() && owner->host.call)
                    owner->host.call(a.function);
                if (a.finalize)
                {
                    canBeStopped = true;
                    stopFunctions.clear();
                    finalized = true;
                }
            }
    }

    bool IsPlaying() const override
    {
        if (finalized)
            return false;
        if (timeStart < 0.0f)
            return true;
        return timeStart + timeLength > owner->time;
    }
    float Factor() const override { return timeStart < 0.0f || timeLength <= 0.0f ? 0.0f : (owner->time - timeStart) / timeLength; }

private:
    struct SubItem
    {
        Static* wnd = nullptr;
        float start = 0.0f, length = 0.0f;
        bool visible = false;
    };
    struct Action
    {
        std::string id, function;
        bool finalize = false;
    };
    std::unique_ptr<Window> wnd;
    std::vector<SubItem> subItems;
    std::vector<Action> actions;
    std::string sound, pdaSection, guard;
    float timeStart = -1.0f, timeLength = 0.0f;
    bool soundPlaying = false, pdaOpened = false, finalized = false;
};

// CUISequenceVideoItem
class VideoItem : public Sequencer::Item
{
public:
    using Item::Item;
    ~VideoItem() override
    {
        StopSounds();
        for (Static* w : {wnd.get(), background.get()})
            if (w && w->GetParent())
                w->GetParent()->DetachChild(w);
    }

    void Load(const XmlReader& xml, const XmlNode* node) override
    {
        Item::Load(xml, node);
        canBeStopped = IsOn(ReadChild(xml, node, "can_be_stopped", 0, "on"), "on");
        backVisible = IsOn(ReadChild(xml, node, "back_show", 0, "on"), "on");
        grabInput = true;
        if (const XmlNode* d = node->Child("delay"))
            delay = std::max(xml.ReadFlt(d, 0.0f), 0.0f);
        const XmlNode* stored = xml.LocalRoot();
        const_cast<XmlReader&>(xml).SetLocalRoot(node);
        if (node->Child("background"))
        {
            background = std::make_unique<Static>("Background");
            XmlInit::InitStatic(xml, "background", 0, background.get(), false);
        }
        wnd = std::make_unique<Static>("Video window");
        XmlInit::InitStatic(xml, "video_wnd", 0, wnd.get(), false);
        const XmlNode* video = node->Child("video_wnd");
        texture = ReadChild(xml, video, "texture", 0, "");
        if (video && xml.ReadAttribInt(video, "fullscreen", 0) != 1)
        {
            // Not full screen: across the screen's width at the film's own shape, in the middle.
            const Rect coords = wnd->GetTextureRect();
            const float w = coords.Width() > 0.0f ? coords.Width() : 1024.0f, h = coords.Width() > 0.0f ? coords.Height() : 768.0f;
            Vec2 size(1024.0f, h * (1024.0f / w));
            if (HasUI() && UI().widescreen)
                size.y *= 1.2f;
            wnd->SetWndSize(size);
            wnd->SetWndPos(Vec2(0.0f, (768.0f - size.y) * 0.5f));
        }
        sound = ReadChild(xml, node, "sound", 0, "");
        const_cast<XmlReader&>(xml).SetLocalRoot(stored);
    }

    void Start() override
    {
        Item::Start();
        playing = true;
        started = false;
        timeStart = owner->time + delay;
        if (backVisible && owner->MainWnd())
            if (Window* back = owner->MainWnd()->FindChild("back"))
                back->Show(true);
    }

    bool Stop(bool force) override
    {
        if (!canBeStopped && !force && IsPlaying())
            return false;
        playing = false;
        for (Static* w : {wnd.get(), background.get()})
            if (w && w->GetParent())
                w->GetParent()->DetachChild(w);
        StopSounds();
        Stopped();
        return true;
    }

    void Update() override
    {
        Item::Update();
        if (owner->time < timeStart)
            return;
        if (!started)
        {
            started = true;
            if (owner->MainWnd())
            {
                if (background)
                    owner->MainWnd()->AttachChild(background.get());
                owner->MainWnd()->AttachChild(wnd.get());
                if (Window* back = owner->MainWnd()->FindChild("back"))
                    back->Show(backVisible);
            }
            // The sound, as one or as "_l" and "_r"; the film runs with it, or for its own length.
            float soundLength = 0.0f;
            if (!sound.empty() && owner->host.playSound)
            {
                soundLength = owner->host.playSound(sound);
                if (soundLength > 0.0f)
                    sounds.push_back(sound);
                else
                    for (const char* side : {"_l", "_r"})
                    {
                        const float l = owner->host.playSound(sound + side);
                        if (l > 0.0f)
                            sounds.push_back(sound + side);
                        soundLength = std::max(soundLength, l);
                    }
            }
            const float videoLength = owner->host.videoLength ? owner->host.videoLength(texture) : 0.0f;
            length = soundLength > 0.0f ? soundLength : videoLength;
            hasVideo = videoLength > 0.0f;
        }
        if (owner->time >= timeStart + length)
            playing = false;
    }

    void OnKeyPress(int) override {}
    bool IsPlaying() const override { return playing; }
    std::string Video() const override { return started && playing && hasVideo ? texture : std::string(); }
    float VideoTime() const override { return started ? owner->time - timeStart : 0.0f; }

private:
    void StopSounds()
    {
        if (owner->host.stopSound)
            for (const std::string& s : sounds)
                owner->host.stopSound(s);
        sounds.clear();
    }
    std::unique_ptr<Static> wnd, background;
    std::string texture, sound;
    std::vector<std::string> sounds;
    float delay = 0.0f, timeStart = 0.0f, length = 0.0f;
    bool playing = false, started = false, backVisible = true, hasVideo = false;
};

Sequencer::Sequencer() = default;
Sequencer::~Sequencer()
{
    items.clear();
}

bool Sequencer::Start(const std::string& sequenceName, float now)
{
    if (active)
        Destroy();
    XmlReader xml;
    if (!HasUI() || !UI().LoadXml(xml, "game_tutorials.xml"))
        return false;
    const XmlNode* root = xml.NavigateToNode(sequenceName, 0);
    const int count = root ? root->ChildCount("item") : 0;
    if (count <= 0)
        return false;
    xml.SetLocalRoot(root);

    time = now;
    name = sequenceName;
    window = std::make_unique<Window>();
    window->SetWindowName("Window");
    playEachItem = xml.ReadInt("play_each_item", 0, 0) != 0;
    persistent = root->Child("persistent") != nullptr;
    overMainMenu = root->Child("over_main_menu") != nullptr;
    const bool wide = UI().widescreen && root->Child("global_wnd_16");
    XmlInit::InitWindow(xml, wide ? "global_wnd_16" : "global_wnd", 0, window.get(), false);
    const XmlNode* global = root->Child("global_wnd");
    const std::string pause = ReadChild(xml, global, "pause_state", 0, "ignore");
    needPauseOn = IsOn(pause, "on");
    needPauseOff = IsOn(pause, "off");
    globalSound = ReadChild(xml, global, "sound", 0, "");
    startFunction = ReadChild(xml, global, "function_on_start", 0, "");
    stopFunction = ReadChild(xml, global, "function_on_stop", 0, "");

    for (int i = 0; i < count; ++i)
    {
        const XmlNode* node = root->Child("item", i);
        std::unique_ptr<Item> item;
        if (IsOn(xml.ReadAttrib(node, "type", ""), "video"))
            item = std::make_unique<VideoItem>(this);
        else
            item = std::make_unique<SimpleItem>(this);
        item->Load(xml, node);
        items.push_back(std::move(item));
    }

    active = true;
    storedPause = host.paused ? host.paused() : false;
    if (host.pause && needPauseOn && !storedPause)
        host.pause(true);
    if (host.pause && needPauseOff && storedPause)
        host.pause(false);
    if (Item* first = NextItem())
        first->Start();
    if (!globalSound.empty() && host.playSound)
        host.playSound(globalSound);
    if (!startFunction.empty() && host.call)
        host.call(startFunction);
    return true;
}

Sequencer::Item* Sequencer::NextItem()
{
    // CUISequencer::GetNextItem: the items whose check function says no are skipped.
    while (!items.empty())
    {
        Item* item = items.front().get();
        if (item->checkFunction.empty() || !host.check || host.check(item->checkFunction))
            return item;
        items.pop_front();
    }
    return nullptr;
}

void Sequencer::Destroy()
{
    const std::string stop = std::move(stopFunction);
    stopFunction.clear();
    if (!globalSound.empty() && host.stopSound)
        host.stopSound(globalSound);
    globalSound.clear();
    items.clear();
    window.reset();
    active = false;
    name.clear();
    if (!stop.empty() && host.call)
        host.call(stop);
}

void Sequencer::Stop()
{
    if (!active)
        return;
    if (!items.empty())
    {
        if (playEachItem)
        {
            Next();
            return;
        }
        items.front()->Stop(true);
    }
    if (host.pause && needPauseOn && !storedPause)
        host.pause(false);
    if (host.pause && needPauseOff && storedPause)
        host.pause(true);
    Destroy();
}

void Sequencer::Next()
{
    if (items.empty() || !items.front()->Stop())
        return;
    items.pop_front();
    if (!items.empty())
        if (Item* item = NextItem())
            item->Start();
}

void Sequencer::OnFrame(float now)
{
    time = now;
    if (!active)
        return;
    if (items.empty())
    {
        Stop();
        return;
    }
    if (!items.front()->IsPlaying())
        Next();
    if (items.empty())
    {
        Stop();
        return;
    }
    items.front()->Update();
    if (window)
        window->Update();
}

void Sequencer::Draw()
{
    if (active && window && window->IsShown())
        window->Draw();
}

bool Sequencer::GrabsInput() const
{
    return active && !items.empty() && items.front()->grabInput;
}

bool Sequencer::OnKeyPress(int dik)
{
    if (!active)
        return false;
    Item* item = items.empty() ? nullptr : items.front().get();
    if (item)
        item->OnKeyPress(dik);
    const bool allowed = item ? item->AllowKey(dik) : true;
    // Escape leaves the sequence (unless the item disables it).
    if (allowed && bindings && bindings->IsBinded("quit", dik))
    {
        Stop();
        return true;
    }
    return !allowed || GrabsInput();
}

std::string Sequencer::PlayingVideo() const
{
    return active && !items.empty() ? items.front()->Video() : std::string();
}

float Sequencer::PlayingVideoTime() const
{
    return active && !items.empty() ? items.front()->VideoTime() : 0.0f;
}
} // namespace noolith::ui
