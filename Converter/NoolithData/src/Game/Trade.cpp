#include "NoolithData/Game/Trade.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

namespace noolith::game
{
namespace
{
float TradeSetting(const Ini& system, const char* line, float fallback)
{
    const std::string* value = system.ReadString("trade", line);
    return value && !value->empty() ? static_cast<float>(std::atof(value->c_str())) : fallback;
}
} // namespace

void TradeParameters::LoadDefaults(const Ini& system)
{
    // (sic) CTradeParameters' defaults take the hostile setting as the friend factor and the
    // friendly one as the enemy factor; the price lies between the two either way.
    buy.defaults = TradeFactors{TradeSetting(system, "buy_price_factor_hostile", 1.0f), TradeSetting(system, "buy_price_factor_friendly", 1.0f)};
    sell.defaults = TradeFactors{TradeSetting(system, "sell_price_factor_hostile", 1.0f), TradeSetting(system, "sell_price_factor_friendly", 1.0f)};
}

void TradeParameters::Process(Action action, const Ini& ini, const std::string& section, const Ini& system)
{
    TradeAction& terms = Of(action);
    terms.Clear();
    if (!ini.SectionExist(section))
        return;
    for (int i = 0, lines = static_cast<int>(ini.LineCount(section)); i < lines; ++i)
    {
        const Ini::Item* line = nullptr;
        if (!ini.ReadLine(section, i, line) || !line || !system.SectionExist(line->name))
            continue;
        if (line->value.empty())
        {
            terms.Disable(line->name);
            continue;
        }
        const float first = static_cast<float>(std::atof(GetItem(line->value, 0).c_str()));
        const float second = ItemCount(line->value) >= 2 ? static_cast<float>(std::atof(GetItem(line->value, 1).c_str())) : first;
        terms.Enable(line->name, TradeFactors{first, second});
    }
}

void TradeParameters::ProcessShow(const Ini& ini, const std::string& section)
{
    hidden.clear();
    if (!ini.SectionExist(section))
        return;
    for (int i = 0, lines = static_cast<int>(ini.LineCount(section)); i < lines; ++i)
    {
        const Ini::Item* line = nullptr;
        if (ini.ReadLine(section, i, line) && line && line->value.empty())
            hidden.insert(line->name);
    }
}

bool TradeParameters::Enabled(Action action, const std::string& section) const
{
    const TradeAction& terms = Of(action);
    if (terms.Disabled(section))
        return false;
    if (terms.Enabled(section))
        return true;
    return !terms.defaultsDisabled;
}

int TradePrice(const TradeParameters& trader, TradeParameters::Action action, const std::string& section, float baseCost, float condition,
    int attitude, float discount)
{
    if (!trader.Enabled(action, section))
        return 0;
    // A worn item is worth less; a broken one still a tenth's worth of its curve.
    const float conditionFactor = std::pow(condition * 0.9f + 0.1f, 0.75f);
    const float relation = attitude == kNoTradeGoodwill ? 0.0f : std::clamp((static_cast<float>(attitude) + 1000.0f) / 2000.0f, 0.0f, 1.0f);
    const TradeFactors& factors = trader.Factors(action, section);
    float actionFactor;
    if (factors.friendFactor <= factors.enemyFactor)
        actionFactor = factors.friendFactor + (factors.enemyFactor - factors.friendFactor) * (1.0f - relation);
    else
        actionFactor = factors.enemyFactor + (factors.friendFactor - factors.enemyFactor) * relation;
    actionFactor = std::clamp(actionFactor, std::min(factors.enemyFactor, factors.friendFactor), std::max(factors.enemyFactor, factors.friendFactor));
    const int price = static_cast<int>(std::floor(baseCost * conditionFactor * actionFactor));
    return static_cast<int>(std::floor(static_cast<float>(price) * discount));
}
} // namespace noolith::game
