//! A trader's terms and stock for the scripts, the port of `ScriptTrade.cpp`
//! (OpenXRay xrGame: `CInventoryOwner`'s `buy_condition`, `sell_condition`,
//! `show_condition` and `buy_supplies`, and `CPurchaseList`). The lists the
//! games' `trade_manager` reads from a trader's ltx become the data crate's
//! trading terms (`game::trade`), and its supplies the items the trader holds.

use crate::alife::SpawnPlace;
use crate::engine::{Core, LogLevel};
use crate::engine_class::ClassBuilder;
use crate::exports::{QUIET, quiet};
use crate::exports_ini::ScriptIni;
use crate::exports_objects::{ObjectHandle, this};
use crate::exports_planner::core;
use crate::server_objects::{Kind, atoi};
use crate::state::{Stack, Value};
use noolith_data::game::trade::{TradeDeal, TradeParameters};
use noolith_data::ini::{get_item, item_count};
use noolith_data::text::atof;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// What the scripts set of the trade, for an engine.
pub struct TradeTerms {
    traders: RefCell<BTreeMap<u16, TradeParameters>>,
    /// `CTradeParameters::buy_item_condition_factor` (0 by default).
    buy_condition_factor: RefCell<BTreeMap<u16, f32>>,
    random: Cell<u32>,
}

impl Default for TradeTerms {
    fn default() -> TradeTerms {
        TradeTerms {
            traders: RefCell::default(),
            buy_condition_factor: RefCell::default(),
            random: Cell::new(0x51ED_270B),
        }
    }
}

impl Core {
    /// Gives a trader's terms to `f`. Everyone who owns an inventory has them
    /// (`CInventoryOwner::reinit` makes them from the game's [trade] factors), and
    /// the scripts' `buy_condition` and `sell_condition` narrow them.
    pub fn with_trade_terms<R>(&self, id: u16, f: impl FnOnce(&mut TradeParameters) -> R) -> R {
        let needs_init = self
            .trade
            .traders
            .try_borrow()
            .is_ok_and(|traders| !traders.contains_key(&id));
        if needs_init {
            let mut defaults = TradeParameters::default();
            defaults.load_defaults(&self.system_ini().borrow());
            if let Ok(mut traders) = self.trade.traders.try_borrow_mut() {
                traders.entry(id).or_insert(defaults);
            }
        }
        if let Ok(mut traders) = self.trade.traders.try_borrow_mut()
            && let Some(terms) = traders.get_mut(&id)
        {
            return f(terms);
        }
        let mut fallback = TradeParameters::default();
        fallback.load_defaults(&self.system_ini().borrow());
        f(&mut fallback)
    }

    /// Returns a trader's `buy_item_condition_factor`: they buy nothing in a worse
    /// condition.
    pub fn trader_buy_condition_factor(&self, id: u16) -> f32 {
        self.trade
            .buy_condition_factor
            .borrow()
            .get(&id)
            .copied()
            .unwrap_or(0.0)
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

/// `buy_condition` and `sell_condition`: (ini, section) for the trader's list
/// for the deal, or (friend factor, enemy factor) for its default factors.
fn condition(stack: &mut Stack, deal: TradeDeal) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let (id, name) = {
        let o = this.try_borrow().map_err(q)?;
        (o.desc.id, o.desc.name.clone())
    };
    if let Value::Number(friend) = stack.value(2) {
        let enemy = stack.number_lenient(3) as f32;
        core.with_trade_terms(id, |terms| terms.set_defaults(deal, friend as f32, enemy));
        return Ok(0);
    }
    let Ok(ini) = stack.get::<ScriptIni>(2) else {
        return Ok(0);
    };
    let Value::Str(section) = stack.value(3) else {
        return Ok(0);
    };
    if !ini.ini.borrow().section_exist(&section) {
        core.log(
            LogLevel::Error,
            &format!("cannot find section {section} (the trade terms of {name})"),
        );
        return Ok(0);
    }
    let system = core.system_ini();
    core.with_trade_terms(id, |terms| {
        terms.process(deal, &ini.ini.borrow(), &section, &system.borrow())
    });
    Ok(0)
}

/// `buy_supplies(ini, section)` (`CPurchaseList::process`): what the trader had
/// goes (all but their own PDA and bolts,
/// `CInventoryOwner::sell_useless_items`), then each line "item = count,
/// probability" puts up to `count` of the item into their hands.
fn buy_supplies(stack: &mut Stack) -> Result<i32, String> {
    let (core, this) = (core(stack)?, this(stack)?);
    let trader = this.try_borrow().map_err(q)?.desc.id;
    let Some(alife) = core.alife() else {
        return Ok(0);
    };
    let Ok(ini) = stack.get::<ScriptIni>(2) else {
        return Ok(0);
    };
    let Value::Str(section) = stack.value(3) else {
        return Ok(0);
    };
    if !ini.ini.borrow().section_exist(&section) {
        return Ok(0);
    }
    if let Some(holder) = alife.object(trader) {
        let held = holder.borrow().children.clone();
        for id in held {
            let Some(item) = alife.object(id) else {
                continue;
            };
            let keep = {
                let i = item.borrow();
                !i.kind.is(Kind::Item)
                    || i.section_name == "bolt"
                    || (i.kind.is(Kind::Pda) && i.original_owner == trader)
            };
            if !keep {
                alife.release(core, &item);
            }
        }
    }
    // The lines are read first, as making an item runs the scripts.
    let lines: Vec<(String, String)> = {
        let list = ini.ini.borrow();
        (0..list.line_count(&section) as i32)
            .filter_map(|k| {
                list.read_line(&section, k)
                    .map(|line| (line.name.clone(), line.value.clone()))
            })
            .collect()
    };
    let random = &core.trade.random;
    for (name, value) in lines {
        if value.is_empty() || !core.system_ini().borrow().section_exist(&name) {
            continue;
        }
        let count = atoi(&get_item(&value, 0, ','));
        let probability = if item_count(&value, ',') >= 2 {
            atof(&get_item(&value, 1, ',')) as f32
        } else {
            1.0
        };
        for _ in 0..count.max(0) {
            random.set(
                random
                    .get()
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223),
            );
            if ((random.get() >> 8) & 0xFFFF) as f32 / 65536.0 > probability {
                continue;
            }
            let Some(holder) = alife.object(trader) else {
                return Ok(0);
            };
            let (position, level_vertex, game_vertex) = {
                let h = holder.borrow();
                (h.position, h.level_vertex_id, h.game_vertex_id)
            };
            alife.spawn_item(
                core,
                &name,
                SpawnPlace {
                    position,
                    level_vertex,
                    game_vertex,
                },
                trader,
                true,
            );
        }
    }
    Ok(0)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// Adds the trade's functions to `game_object` (`ExportTrade`).
pub(crate) fn add_trade(class: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    class
        .function("buy_condition", f!(|s| condition(s, TradeDeal::Buy)))
        .function("sell_condition", f!(|s| condition(s, TradeDeal::Sell)))
        .function(
            "show_condition",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let id = this.try_borrow().map_err(q)?.desc.id;
                let Ok(ini) = s.get::<ScriptIni>(2) else {
                    return Ok(0);
                };
                let Value::Str(section) = s.value(3) else {
                    return Ok(0);
                };
                core.with_trade_terms(id, |terms| terms.process_show(&ini.ini.borrow(), &section));
                Ok(0)
            }),
        )
        .function("buy_supplies", f!(buy_supplies))
        .function(
            "buy_item_condition_factor",
            f!(|s| {
                let (core, this) = (core(s)?, this(s)?);
                let id = this.try_borrow().map_err(q)?.desc.id;
                core.trade
                    .buy_condition_factor
                    .borrow_mut()
                    .insert(id, s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;
    use noolith_data::game::trade::TradeDeal;

    const SYSTEM: &str = "[actor]\nclass = O_ACTOR\n[stalker]\nclass = AI_STL_S\n[trade]\nbuy_price_factor_hostile = 0.3\nbuy_price_factor_friendly = 0.6\n\
        [item]\ninv_grid_x = 1\ninv_grid_y = 1\n[medkit]:item\nclass = II_MEDKI\n[bread]:item\nclass = II_FOOD\n[bolt]:item\nclass = II_BOLT\n";
    const GLOBALS: &str = "function start_game_callback() end
        class 'se_stalker' (cse_alife_human_stalker) function se_stalker:__init(section) super(section) end
        terms = create_ini_file('[buy]\\nmedkit = 0.5, 0.7\\nbread\\nnot_in_the_game = 1\\n[sell]\\nbread = 2\\n[show]\\nmedkit\\nbread = 1\\n[supplies]\\nbread = 2, 1\\nmedkit = 3, 0\\nnot_in_the_game = 4\\nbolt\\n')";

    #[test]
    fn a_traders_terms_and_supplies_are_what_the_scripts_read_them() {
        let (mut engine, log) = engine(&[
            ("configs/system.ltx", SYSTEM),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/script.ltx",
                "[common]\nclass_registrators = registrator.register\n",
            ),
            ("scripts/_g.script", GLOBALS),
            (
                "scripts/registrator.script",
                "function register(factory) factory:register('vector', '_G.se_stalker', 'AI_STL_S', 'script_stalker') end",
            ),
        ]);
        engine.start();
        assert_eq!(engine.start_game(), Ok(()), "{:?}", log.borrow());
        assert_eq!(
            engine
                .lua()
                .run_str("return alife():create('stalker', vector():set(3, 0, 4), 0, 0).id")
                .unwrap(),
            vec![Value::Number(1.0)]
        );
        engine
            .spawn_object(ObjectSpawn {
                id: 1,
                name: "sid".into(),
                section: "stalker".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        let run = |engine: &mut crate::Engine, code: &str| {
            engine
                .lua()
                .run_str(&format!("local sid = level.object_by_id(1) {code}"))
                .unwrap()
        };

        // Before the scripts say anything: the game's factors, and everything dealt in.
        let core = engine.core();
        assert_eq!(
            core.with_trade_terms(1, |terms| (
                terms.factors(TradeDeal::Buy, "medkit").friend_factor,
                terms.factors(TradeDeal::Buy, "medkit").enemy_factor
            )),
            (0.3, 0.6)
        );
        assert_eq!(core.trader_buy_condition_factor(1), 0.0);
        run(
            &mut engine,
            "sid:buy_condition(terms, 'buy') sid:sell_condition(terms, 'sell') sid:show_condition(terms, 'show') sid:sell_condition(1.5, 2.5) sid:buy_item_condition_factor(0.4) sid:buy_condition(terms, 'nowhere')",
        );
        let core = engine.core();
        let seen = core.with_trade_terms(1, |terms| {
            (
                terms.enabled(TradeDeal::Buy, "medkit"),
                terms.enabled(TradeDeal::Buy, "bread"),
                terms.factors(TradeDeal::Buy, "medkit").enemy_factor,
                terms.factors(TradeDeal::Sell, "bread").friend_factor,
                terms.factors(TradeDeal::Sell, "medkit").enemy_factor,
                terms.shown("medkit"),
                terms.shown("bread"),
            )
        });
        assert_eq!(seen, (true, false, 0.7, 2.0, 2.5, false, true));
        assert_eq!(core.trader_buy_condition_factor(1), 0.4);
        assert!(
            log.borrow()
                .iter()
                .any(|line| line.contains("cannot find section nowhere (the trade terms of sid)")),
            "{:?}",
            log.borrow()
        );

        // The supplies: what they had goes but the bolt, and what the list gives comes.
        let seen = run(
            &mut engine,
            "alife():create('medkit', vector(), 0, 0, 1) alife():create('bolt', vector(), 0, 0, 1)
             sid:buy_supplies(terms, 'supplies')
             local have = {} sid:inventory_for_each(function(item) have[#have + 1] = item:section() end)
             return table.concat(have, ' ')",
        );
        assert_eq!(seen, vec![Value::Str("bolt bread bread".into())]);
    }
}
