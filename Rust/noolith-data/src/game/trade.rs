//! X-Ray's trading terms. The port of
//! `Converter/NoolithData/src/Game/Trade.cpp` (OpenXRay xrGame:
//! `CTradeFactors`, `CTradeActionParameters`, `CTradeParameters` and
//! `CTrade::GetItemPrice`).
//!
//! It has what a trader buys and sells, and for how much of an item's cost, by
//! the lists their scripts read (the trade ltx files' buy, sell and supply
//! sections), and the price of an item between a trader and the player.

use crate::cpp::{clamp_f32, f32_to_i32, max_f32, min_f32};
use crate::ini::{Ini, get_item, item_count};
use crate::text::atof;
use std::collections::{BTreeMap, BTreeSet};

/// `CTradeFactors`: the part of an item's cost paid at the best and at the
/// worst relation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TradeFactors {
    pub friend_factor: f32,
    pub enemy_factor: f32,
}

impl Default for TradeFactors {
    fn default() -> Self {
        TradeFactors {
            friend_factor: 1.0,
            enemy_factor: 1.0,
        }
    }
}

/// `CTradeActionParameters`: the sections a trader deals in one way (buying or
/// selling), with their factors.
#[derive(Clone, Debug, Default)]
pub struct TradeAction {
    pub defaults: TradeFactors,
    pub defaults_disabled: bool,
    enabled: BTreeMap<String, TradeFactors>,
    disabled: BTreeSet<String>,
}

impl TradeAction {
    pub fn clear(&mut self) {
        self.enabled.clear();
        self.disabled.clear();
    }

    pub fn enable(&mut self, section: &str, factors: TradeFactors) {
        self.enabled.insert(section.to_string(), factors);
    }

    pub fn disable(&mut self, section: &str) {
        self.disabled.insert(section.to_string());
    }

    pub fn enabled(&self, section: &str) -> bool {
        self.enabled.contains_key(section)
    }

    pub fn disabled(&self, section: &str) -> bool {
        self.disabled.contains(section)
    }

    /// Returns the section's own factors, or else the default ones.
    pub fn factors(&self, section: &str) -> &TradeFactors {
        self.enabled.get(section).unwrap_or(&self.defaults)
    }
}

/// Which way a trader deals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeDeal {
    /// The trader buys (the player sells).
    Buy,
    /// The trader sells (the player buys).
    Sell,
}

/// `CTradeParameters`: a trader's buying, selling and showing terms.
#[derive(Clone, Debug, Default)]
pub struct TradeParameters {
    buy: TradeAction,
    sell: TradeAction,
    hidden: BTreeSet<String>,
}

fn trade_setting(system: &Ini, line: &str, fallback: f32) -> f32 {
    match system.read_string("trade", line) {
        Some(value) if !value.is_empty() => atof(value) as f32,
        _ => fallback,
    }
}

impl TradeParameters {
    /// Reads the game's default factors: system.ltx's [trade]
    /// `*_price_factor_hostile` and `_friendly`.
    pub fn load_defaults(&mut self, system: &Ini) {
        // Sic: `CTradeParameters`' defaults take the hostile setting as the friend
        // factor, and the friendly one as the enemy factor. The price lies between the
        // two either way.
        self.buy.defaults = TradeFactors {
            friend_factor: trade_setting(system, "buy_price_factor_hostile", 1.0),
            enemy_factor: trade_setting(system, "buy_price_factor_friendly", 1.0),
        };
        self.sell.defaults = TradeFactors {
            friend_factor: trade_setting(system, "sell_price_factor_hostile", 1.0),
            enemy_factor: trade_setting(system, "sell_price_factor_friendly", 1.0),
        };
    }

    /// `buy_condition` and `sell_condition(ini, section)`: the lines "item =
    /// factor, factor" (an item the game has; one factor counts for both) enable an
    /// item with its factors, and "item" alone forbids it.
    pub fn process(&mut self, deal: TradeDeal, ini: &Ini, section: &str, system: &Ini) {
        let terms = self.of_mut(deal);
        terms.clear();
        let Some(lines) = ini.find_section(section) else {
            return;
        };
        for line in &lines.data {
            if !system.section_exist(&line.name) {
                continue;
            }
            if line.value.is_empty() {
                terms.disable(&line.name);
                continue;
            }
            let first = atof(&get_item(&line.value, 0, ',')) as f32;
            let second = if item_count(&line.value, ',') >= 2 {
                atof(&get_item(&line.value, 1, ',')) as f32
            } else {
                first
            };
            terms.enable(
                &line.name,
                TradeFactors {
                    friend_factor: first,
                    enemy_factor: second,
                },
            );
        }
    }

    /// `show_condition(ini, section)`: the items named without a value aren't shown
    /// for sale.
    pub fn process_show(&mut self, ini: &Ini, section: &str) {
        self.hidden.clear();
        let Some(lines) = ini.find_section(section) else {
            return;
        };
        for line in &lines.data {
            if line.value.is_empty() {
                self.hidden.insert(line.name.clone());
            }
        }
    }

    /// `buy_condition` and `sell_condition(friend factor, enemy factor)`: the
    /// default factors.
    pub fn set_defaults(&mut self, deal: TradeDeal, friend_factor: f32, enemy_factor: f32) {
        self.of_mut(deal).defaults = TradeFactors {
            friend_factor,
            enemy_factor,
        };
    }

    /// Returns whether the trader deals in the section that way.
    pub fn enabled(&self, deal: TradeDeal, section: &str) -> bool {
        let terms = self.of(deal);
        if terms.disabled(section) {
            return false;
        }
        if terms.enabled(section) {
            return true;
        }
        !terms.defaults_disabled
    }

    pub fn factors(&self, deal: TradeDeal, section: &str) -> &TradeFactors {
        self.of(deal).factors(section)
    }

    pub fn shown(&self, section: &str) -> bool {
        !self.hidden.contains(section)
    }

    /// Returns the terms of one way of dealing.
    pub fn of(&self, deal: TradeDeal) -> &TradeAction {
        match deal {
            TradeDeal::Buy => &self.buy,
            TradeDeal::Sell => &self.sell,
        }
    }

    pub fn of_mut(&mut self, deal: TradeDeal) -> &mut TradeAction {
        match deal {
            TradeDeal::Buy => &mut self.buy,
            TradeDeal::Sell => &mut self.sell,
        }
    }
}

/// `NO_GOODWILL`: the two have no attitude to each other.
pub const NO_TRADE_GOODWILL: i32 = -2147483647;

/// `CTrade::GetItemPrice` between a trader and the player: the item's cost by
/// its condition, by the trader's factor for the deal (between its enemy and
/// friend factors by the attitude, -1000..1000) and by the scripts' discount.
/// Returns 0 when the trader doesn't deal in the item that way.
pub fn trade_price(
    trader: &TradeParameters,
    deal: TradeDeal,
    section: &str,
    base_cost: f32,
    condition: f32,
    attitude: i32,
    discount: f32,
) -> i32 {
    if !trader.enabled(deal, section) {
        return 0;
    }
    // A worn item is worth less, and a broken one still a tenth's worth of its
    // curve.
    let condition_factor = (condition * 0.9 + 0.1).powf(0.75);
    let relation = if attitude == NO_TRADE_GOODWILL {
        0.0
    } else {
        clamp_f32((attitude as f32 + 1000.0) / 2000.0, 0.0, 1.0)
    };
    let factors = trader.factors(deal, section);
    let action_factor = if factors.friend_factor <= factors.enemy_factor {
        factors.friend_factor + (factors.enemy_factor - factors.friend_factor) * (1.0 - relation)
    } else {
        factors.enemy_factor + (factors.friend_factor - factors.enemy_factor) * relation
    };
    let action_factor = clamp_f32(
        action_factor,
        min_f32(factors.enemy_factor, factors.friend_factor),
        max_f32(factors.enemy_factor, factors.friend_factor),
    );
    let price = f32_to_i32((base_cost * condition_factor * action_factor).floor());
    f32_to_i32((price as f32 * discount).floor())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    /// The C++ tests' `TestTrade`.
    #[test]
    fn trade() {
        let system = Ini::parse(
            "[trade]\nbuy_price_factor_hostile = 0.2\nbuy_price_factor_friendly = 0.4\nsell_price_factor_hostile = 2\nsell_price_factor_friendly = 1.5\n\
             [medkit]\ncost = 100\n[vodka]\ncost = 50\n[wpn_pm]\ncost = 400\n",
            "",
            &NoFiles,
        );
        let lists = Ini::parse(
            "[buy]\nmedkit = 0.5, 0.3\nvodka\nwpn_pm = 0.6\nno_such_item = 1, 1\n[sell]\nmedkit = 1.2, 2\n[show]\nvodka\nmedkit = 1\n",
            "",
            &NoFiles,
        );

        let mut trader = TradeParameters::default();
        trader.load_defaults(&system);
        // The game's default factors.
        assert!(
            trader.factors(TradeDeal::Buy, "bread").friend_factor == 0.2
                && trader.factors(TradeDeal::Sell, "bread").enemy_factor == 1.5
        );
        trader.process(TradeDeal::Buy, &lists, "buy", &system);
        trader.process(TradeDeal::Sell, &lists, "sell", &system);
        trader.process_show(&lists, "show");
        // A list enables items with factors, forbids those named alone, and leaves the
        // rest to the defaults.
        assert!(
            trader.enabled(TradeDeal::Buy, "medkit")
                && !trader.enabled(TradeDeal::Buy, "vodka")
                && trader.enabled(TradeDeal::Buy, "bread")
        );
        assert!(!trader.of(TradeDeal::Buy).enabled("no_such_item"));
        // One factor counts for both relations.
        assert!(
            trader.factors(TradeDeal::Buy, "wpn_pm").friend_factor == 0.6
                && trader.factors(TradeDeal::Buy, "wpn_pm").enemy_factor == 0.6
        );
        // The items a show list names alone aren't shown.
        assert!(!trader.shown("vodka") && trader.shown("medkit") && trader.shown("bread"));

        // A medkit bought by the trader at 0.5 (friend) to 0.3 (enemy) of its 100: the
        // price lies between the enemy's and the friend's factor by the attitude.
        assert_eq!(
            trade_price(&trader, TradeDeal::Buy, "medkit", 100.0, 1.0, 1000, 1.0),
            50
        );
        assert_eq!(
            trade_price(&trader, TradeDeal::Buy, "medkit", 100.0, 1.0, -1000, 1.0),
            30
        );
        assert_eq!(
            trade_price(&trader, TradeDeal::Buy, "medkit", 100.0, 1.0, 0, 1.0),
            40
        );
        // Selling has its own factors, and no attitude counts as the worst.
        assert_eq!(
            trade_price(&trader, TradeDeal::Sell, "medkit", 100.0, 1.0, 1000, 1.0),
            120
        );
        assert_eq!(
            trade_price(
                &trader,
                TradeDeal::Sell,
                "medkit",
                100.0,
                1.0,
                NO_TRADE_GOODWILL,
                1.0
            ),
            200
        );
        // An item the trader doesn't buy has no price.
        assert_eq!(
            trade_price(&trader, TradeDeal::Buy, "vodka", 50.0, 1.0, 0, 1.0),
            0
        );
        // Wear lowers the price, and the scripts' discount applies last.
        let worn = trade_price(&trader, TradeDeal::Buy, "wpn_pm", 400.0, 0.5, 0, 1.0);
        assert!(worn > 0 && worn < 240);
        assert_eq!(
            trade_price(&trader, TradeDeal::Buy, "wpn_pm", 400.0, 1.0, 0, 0.5),
            120
        );

        trader.set_defaults(TradeDeal::Buy, 0.7, 0.1);
        assert!(trader.factors(TradeDeal::Buy, "bread").friend_factor == 0.7);
        trader.of_mut(TradeDeal::Buy).defaults_disabled = true;
        assert!(
            !trader.enabled(TradeDeal::Buy, "bread") && trader.enabled(TradeDeal::Buy, "medkit")
        );
    }
}
