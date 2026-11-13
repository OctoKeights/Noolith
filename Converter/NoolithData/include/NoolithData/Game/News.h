#pragma once
// The actor's news (OpenXRay xrGame: GAME_NEWS_DATA, CActor::AddGameNews and its deferred
// messages): what the scripts' give_game_news shows on the HUD's message list and the PDA's log
// keeps. Plain C++, no Unreal.
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace noolith::game
{
constexpr int kDefaultNewsShowTime = 5000; // ms on the HUD

struct GameNews
{
    enum class Type
    {
        News = 0,
        Talk = 1
    };
    Type type = Type::News;
    std::string caption, text; // string table ids or the text itself
    std::string texture;
    float textureRect[4] = {0.0f, 0.0f, 0.0f, 0.0f}; // left, top, right, bottom; all 0: the texture's own
    int showTime = kDefaultNewsShowTime;
    uint64_t receiveTime = 0; // game time, ms
};

class NewsLog
{
public:
    /** CActor::AddGameNews: stamped with the game time and kept; the HUD takes it with TakeNew. */
    void Add(GameNews news, uint64_t gameTime)
    {
        news.receiveTime = gameTime;
        all.push_back(std::move(news));
        ++unseen;
    }
    /** AddGameNews_deffered: added once delayMs of the engine's clock have passed. */
    void AddDeferred(GameNews news, uint32_t delayMs, uint32_t timeGlobalMs) { deferred.push_back({std::move(news), timeGlobalMs + delayMs}); }
    /** UpdateDefferedMessages. */
    void Update(uint32_t timeGlobalMs, uint64_t gameTime)
    {
        for (size_t i = 0; i < deferred.size();)
        {
            if (deferred[i].time > timeGlobalMs)
            {
                ++i;
                continue;
            }
            GameNews news = std::move(deferred[i].news);
            deferred.erase(deferred.begin() + static_cast<std::ptrdiff_t>(i));
            Add(std::move(news), gameTime);
        }
    }
    /** ClearGameNews. */
    void Clear()
    {
        all.clear();
        deferred.clear();
        unseen = 0;
    }
    /** Everything received, oldest first (the PDA's log). */
    const std::vector<GameNews>& All() const { return all; }
    size_t DeferredCount() const { return deferred.size(); }
    /** The news received since the last call (the HUD's message list shows each for its showTime). */
    std::vector<GameNews> TakeNew()
    {
        std::vector<GameNews> fresh(all.end() - static_cast<std::ptrdiff_t>(unseen), all.end());
        unseen = 0;
        return fresh;
    }

private:
    struct Deferred
    {
        GameNews news;
        uint32_t time = 0;
    };
    std::vector<GameNews> all;
    std::vector<Deferred> deferred;
    size_t unseen = 0;
};
} // namespace noolith::game
