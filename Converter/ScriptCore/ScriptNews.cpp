// The news for the scripts (OpenXRay xrGame: give_news in script_game_object_script3.cpp,
// CActor::AddGameNews): game_object's give_game_news in each game's form and clear_game_news, kept
// in the library's news log (NoolithData/Game/News.h) for the HUD's message list and the PDA's log.
#include "Compiler.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Game/News.h"
#include "NoolithData/Ui/UiGame.h"
#include "ScriptCore.h"
#include "ScriptMath.h"
#include <memory>
#include <string>

namespace noolith::script
{
namespace
{
game::NewsLog& NewsLogOf(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("news");
    if (!kept)
        kept = std::make_shared<game::NewsLog>();
    return *static_cast<game::NewsLog*>(kept.get());
}

void GiveNews(GameObject* self, const char* caption, const char* text, const char* texture, const float* rect, int delay, int showTime, int type)
{
    Engine& engine = self->GetEngine();
    game::GameNews news;
    news.type = type == 1 ? game::GameNews::Type::Talk : game::GameNews::Type::News;
    news.caption = caption ? caption : "";
    news.text = text ? text : "";
    news.texture = texture ? texture : "";
    if (rect)
        for (int i = 0; i < 4; ++i)
            news.textureRect[i] = rect[i];
    if (showTime != 0)
        news.showTime = showTime;
    if (delay == 0)
        NewsLogOf(engine).Add(std::move(news), engine.GetHost().GameTime());
    else
        NewsLogOf(engine).AddDeferred(std::move(news), static_cast<uint32_t>(delay), engine.GetHost().TimeGlobal());
}

// Shadow of Chernobyl's form: the icon's rectangle as x, y, width, height.
bool ActorGiveNewsRect(GameObject* self, const char* text, const char* texture, Frect rect, int delay, int showTime)
{
    const float r[4] = {rect.x1, rect.y1, rect.x1 + rect.x2, rect.y1 + rect.y2};
    GiveNews(self, nullptr, text, texture, r, delay, showTime, 0);
    return true;
}
// Clear Sky's and Call of Pripyat's forms.
void ActorGiveNews(GameObject* self, const char* caption, const char* text, const char* texture, int delay, int showTime)
{
    GiveNews(self, caption, text, texture, nullptr, delay, showTime, 0);
}
void ActorGiveNewsTyped(GameObject* self, const char* caption, const char* text, const char* texture, int delay, int showTime, int type)
{
    GiveNews(self, caption, text, texture, nullptr, delay, showTime, type);
}
void ActorClearNews(GameObject* self) { NewsLogOf(self->GetEngine()).Clear(); }
} // namespace

game::NewsLog& Engine::News()
{
    return NewsLogOf(*this);
}

void Engine::UpdateNews()
{
    game::NewsLog& log = NewsLogOf(*this);
    log.Update(host.TimeGlobal(), host.GameTime());
    // CActor::AddGameNews: onto the HUD's message list, once the game's UI is up to show it.
    if (IsGameUiActive() && HasGameUi())
        for (const game::GameNews& news : log.TakeNew())
            GameUi().AddNews(news);
}

void ExportNews(luabind::class_<GameObject>& gameObject)
{
    gameObject
        .def("give_game_news", &ActorGiveNewsRect)
        .def("give_game_news", &ActorGiveNews)
        .def("give_game_news", &ActorGiveNewsTyped)
        .def("clear_game_news", &ActorClearNews);
}
} // namespace noolith::script
