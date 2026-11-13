#pragma once
// X-Ray's trading terms (OpenXRay xrGame: CTradeFactors, CTradeActionParameters, CTradeParameters,
// CTrade::GetItemPrice): what a trader buys and sells and for how much of an item's cost, by the
// lists their scripts read (the trade ltx files' buy, sell and supply sections), and the price of
// an item between a trader and the player. Plain C++, no Unreal.
#include "NoolithData/Export.h"

#include <map>
#include <set>
#include <string>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
/** CTradeFactors: the part of an item's cost paid at the best and at the worst relation. */
struct TradeFactors
{
    float friendFactor = 1.0f;
    float enemyFactor = 1.0f;
};

/** CTradeActionParameters: the sections a trader deals in one way (buying or selling), with their factors. */
class TradeAction
{
public:
    void Clear()
    {
        enabled.clear();
        disabled.clear();
    }
    void Enable(const std::string& section, const TradeFactors& factors) { enabled[section] = factors; }
    void Disable(const std::string& section) { disabled.insert(section); }
    bool Enabled(const std::string& section) const { return enabled.count(section) != 0; }
    bool Disabled(const std::string& section) const { return disabled.count(section) != 0; }
    /** The section's own factors, else the default ones. */
    const TradeFactors& Factors(const std::string& section) const
    {
        const auto it = enabled.find(section);
        return it != enabled.end() ? it->second : defaults;
    }
    TradeFactors defaults;
    bool defaultsDisabled = false;

private:
    std::map<std::string, TradeFactors> enabled;
    std::set<std::string> disabled;
};

/** CTradeParameters: a trader's buying, selling and showing terms. */
class TradeParameters
{
public:
    enum class Action
    {
        Buy,  // the trader buys (the player sells)
        Sell  // the trader sells (the player buys)
    };
    /** The game's default factors: system.ltx's [trade] *_price_factor_hostile and _friendly. */
    NOOLITH_DATA_API void LoadDefaults(const Ini& system);
    /**
     * buy_condition / sell_condition(ini, section): the lines "item = factor, factor" (an item the
     * game has; one factor counts for both) enable an item with its factors, "item" alone forbids it.
     */
    NOOLITH_DATA_API void Process(Action action, const Ini& ini, const std::string& section, const Ini& system);
    /** show_condition(ini, section): the items named without a value aren't shown for sale. */
    NOOLITH_DATA_API void ProcessShow(const Ini& ini, const std::string& section);
    /** buy_condition / sell_condition(friend factor, enemy factor): the default factors. */
    void SetDefaults(Action action, float friendFactor, float enemyFactor) { Of(action).defaults = TradeFactors{friendFactor, enemyFactor}; }
    /** The trader deals in the section that way. */
    NOOLITH_DATA_API bool Enabled(Action action, const std::string& section) const;
    const TradeFactors& Factors(Action action, const std::string& section) const { return Of(action).Factors(section); }
    bool Shown(const std::string& section) const { return hidden.count(section) == 0; }

private:
    TradeAction& Of(Action action) { return action == Action::Buy ? buy : sell; }
    const TradeAction& Of(Action action) const { return action == Action::Buy ? buy : sell; }
    TradeAction buy, sell;
    std::set<std::string> hidden;
};

constexpr int kNoTradeGoodwill = -2147483647; // NO_GOODWILL: the two have no attitude to each other

/**
 * CTrade::GetItemPrice between a trader and the player: the item's cost by its condition, by the
 * trader's factor for the deal (between its enemy and friend factors by the attitude, -1000..1000)
 * and by the scripts' discount. 0 when the trader doesn't deal in the item that way.
 */
NOOLITH_DATA_API int TradePrice(const TradeParameters& trader, TradeParameters::Action action, const std::string& section, float baseCost,
    float condition, int attitude, float discount);
} // namespace noolith::game
