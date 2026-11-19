// A trader's terms and stock for the scripts (OpenXRay xrGame: CInventoryOwner's buy_condition,
// sell_condition, show_condition and buy_supplies, CPurchaseList): the lists the games'
// trade_manager reads from a trader's ltx become the library's trading terms
// (NoolithData/Game/Trade.h), and its supplies the items the trader holds.
#include "Compiler.h"
#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Game/Trade.h"
#include "NoolithData/Ini.h"
#include "ScriptCore.h"
#include "ScriptIni.h"
#include <cstdlib>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith::script
{
namespace
{
struct TradeTerms
{
    std::map<uint16_t, game::TradeParameters> traders;
    std::map<uint16_t, float> buyConditionFactor; // CTradeParameters::buy_item_condition_factor (0 by default)
    uint32_t randomState = 0x51ED270Bu;
};

TradeTerms& TradeTermsOf(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("trade");
    if (!kept)
        kept = std::make_shared<TradeTerms>();
    return *static_cast<TradeTerms*>(kept.get());
}

// A trader's terms, starting from the game's default factors.
game::TradeParameters& TermsOf(GameObject* self)
{
    Engine& engine = self->GetEngine();
    std::map<uint16_t, game::TradeParameters>& traders = TradeTermsOf(engine).traders;
    const auto found = traders.find(self->id());
    if (found != traders.end())
        return found->second;
    game::TradeParameters terms;
    if (const Ini* system = engine.SystemIni())
        terms.LoadDefaults(*system);
    return traders.emplace(self->id(), terms).first->second;
}

void TradeProcess(GameObject* self, game::TradeParameters::Action action, ScriptIni* ini, const char* section)
{
    const Ini* system = self->GetEngine().SystemIni();
    if (!ini || !section || !system)
        return;
    if (!ini->Get().SectionExist(section))
    {
        self->GetEngine().Log(LogLevel::Error, std::string("cannot find section ") + section + " (the trade terms of " + self->name() + ")");
        return;
    }
    TermsOf(self).Process(action, ini->Get(), section, *system);
}

void TradeBuyCondition(GameObject* self, ScriptIni* ini, const char* section) { TradeProcess(self, game::TradeParameters::Action::Buy, ini, section); }
void TradeSellCondition(GameObject* self, ScriptIni* ini, const char* section) { TradeProcess(self, game::TradeParameters::Action::Sell, ini, section); }
void TradeBuyFactors(GameObject* self, float friendFactor, float enemyFactor)
{
    TermsOf(self).SetDefaults(game::TradeParameters::Action::Buy, friendFactor, enemyFactor);
}
void TradeSellFactors(GameObject* self, float friendFactor, float enemyFactor)
{
    TermsOf(self).SetDefaults(game::TradeParameters::Action::Sell, friendFactor, enemyFactor);
}
void TradeShowCondition(GameObject* self, ScriptIni* ini, const char* section)
{
    if (ini && section)
        TermsOf(self).ProcessShow(ini->Get(), section);
}

// buy_supplies(ini, section) (CPurchaseList::process): what the trader had goes (all but their
// own PDA and bolts, CInventoryOwner::sell_useless_items), then each line "item = count,
// probability" puts up to count of the item into their hands.
void TradeBuySupplies(GameObject* self, ScriptIni* ini, const char* section)
{
    Engine& engine = self->GetEngine();
    ALifeSimulator* alife = engine.ALife();
    const Ini* system = engine.SystemIni();
    if (!alife || !ini || !section || !system || !ini->Get().SectionExist(section))
        return;
    const uint16_t trader = self->id();
    if (const ServerDynamicObject* holder = alife->Object(trader))
    {
        const std::vector<uint16_t> held = holder->children;
        for (uint16_t id : held)
        {
            ServerDynamicObject* item = alife->Object(id);
            if (!dynamic_cast<ServerItem*>(item) || item->sectionName == "bolt")
                continue;
            if (const ServerItemPda* pda = dynamic_cast<const ServerItemPda*>(item); pda && pda->originalOwner == trader)
                continue;
            alife->Release(item);
        }
    }
    TradeTerms& terms = TradeTermsOf(engine);
    const Ini& list = ini->Get();
    for (int k = 0, lines = static_cast<int>(list.LineCount(section)); k < lines; ++k)
    {
        const Ini::Item* line = nullptr;
        if (!list.ReadLine(section, k, line) || !line || line->value.empty() || !system->SectionExist(line->name))
            continue;
        const int count = std::atoi(GetItem(line->value, 0).c_str());
        const float probability = ItemCount(line->value) >= 2 ? static_cast<float>(std::atof(GetItem(line->value, 1).c_str())) : 1.0f;
        for (int i = 0; i < count; ++i)
        {
            terms.randomState = terms.randomState * 1664525u + 1013904223u;
            if (static_cast<float>((terms.randomState >> 8) & 0xFFFFu) / 65536.0f > probability)
                continue;
            const ServerDynamicObject* holder = alife->Object(trader);
            if (!holder)
                return;
            alife->SpawnItem(line->name, holder->position, holder->levelVertexId, holder->gameVertexId, trader, true);
        }
    }
}
// buy_item_condition_factor(factor): they buy nothing in a worse condition.
void TradeBuyItemConditionFactor(GameObject* self, float factor) { TradeTermsOf(self->GetEngine()).buyConditionFactor[self->id()] = factor; }
} // namespace

float TraderBuyConditionFactor(Engine& engine, uint16_t id)
{
    const std::map<uint16_t, float>& factors = TradeTermsOf(engine).buyConditionFactor;
    const auto found = factors.find(id);
    return found != factors.end() ? found->second : 0.0f;
}

const game::TradeParameters* Engine::TradeTermsOfTrader(uint16_t id)
{
    // Everyone who owns an inventory has terms (CInventoryOwner::reinit makes them from the
    // game's [trade] factors); the scripts' buy_condition and sell_condition narrow them.
    std::map<uint16_t, game::TradeParameters>& traders = TradeTermsOf(*this).traders;
    const auto found = traders.find(id);
    if (found != traders.end())
        return &found->second;
    game::TradeParameters terms;
    if (const Ini* system = SystemIni())
        terms.LoadDefaults(*system);
    return &traders.emplace(id, terms).first->second;
}

void ExportTrade(luabind::class_<GameObject>& gameObject)
{
    gameObject
        .def("buy_condition", &TradeBuyCondition)
        .def("buy_condition", &TradeBuyFactors)
        .def("sell_condition", &TradeSellCondition)
        .def("sell_condition", &TradeSellFactors)
        .def("show_condition", &TradeShowCondition)
        .def("buy_supplies", &TradeBuySupplies)
        .def("buy_item_condition_factor", &TradeBuyItemConditionFactor);
}
} // namespace noolith::script
