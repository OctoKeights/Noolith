//! The health of the people and monsters on a level: the plain C++ of
//! Unreal's `UNoolithHealthComponent` (NoolithCombat.cpp, on the
//! `unreal-last` branch).
//!
//! What a hit does to one, and its bleeding and healing, are X-Ray's
//! `CEntityCondition` (`noolith_data::game::combat`). This module reads one's
//! condition from its spawn section, says what its body is to a bullet, and
//! keeps it on the game's clock until it dies.

use std::rc::Rc;

use noolith_data::game::combat::{ArmorFormula, BoneProtections, EntityCondition, Hit};
use noolith_data::ini::Ini;

/// How much faster than the real one the games' clock runs, as their
/// alife.ltx has it (Unreal's fixed `TimeFactor`): the clock to wind bleeding
/// and healing on by where the game's own isn't known.
pub const TIME_FACTOR: f32 = 10.0;
/// How often the clock is wound on (s): bleeding and healing are slow.
const TICK: f32 = 0.25;
/// What a stalker's body is to a bullet, and a monster's.
pub const HUMAN: &str = "creatures\\human";
pub const MEDIUM: &str = "creatures\\medium";

/// One's health.
pub struct Health {
    pub condition: EntityCondition,
    /// The game material its body is to a bullet.
    pub body_material: &'static str,
    dead: bool,
    /// The real time since the clock was last wound on (s).
    since: f32,
}

impl Health {
    /// One's health from its section (`AddTo`); `None` if the game has no
    /// such section.
    pub fn load(ini: &Ini, section: &str) -> Option<Health> {
        let section = section.to_lowercase();
        if section.is_empty() || !ini.section_exist(&section) {
            return None;
        }
        let mut condition = EntityCondition::default();
        condition.load(ini, &section);
        // Stalkers are human; monsters by their build (X-Ray's bones'
        // materials).
        let stalker = matches!(
            ini.read_string(&section, "class"),
            Some("AI_STL_S" | "AI_STL")
        );
        if let Some(bones) = ini.read_string(&section, "bones_protection_sect") {
            let mut armor = BoneProtections::default();
            armor.formula = ArmorFormula::Npc;
            armor.load(ini, bones);
            condition.bone_armor = Some(Rc::new(armor));
        }
        Some(Health {
            condition,
            body_material: if stalker { HUMAN } else { MEDIUM },
            dead: false,
            since: 0.0,
        })
    }

    pub fn dead(&self) -> bool {
        self.dead
    }

    /// Dead already, as it came onto the level (`SetDead`).
    pub fn set_dead(&mut self) {
        self.condition.health = 0.0;
        self.dead = true;
    }

    /// Takes a hit (`ApplyHit`). True if it died of it.
    pub fn apply_hit(&mut self, hit: &Hit) -> bool {
        if self.dead {
            return false;
        }
        self.condition.apply_hit(hit, None, None);
        self.died()
    }

    /// `dt` real seconds go by (`TickComponent`), with the game's clock running
    /// `time_factor` times as fast: wounds bleed, health comes back. True if it
    /// died of it.
    pub fn update(&mut self, dt: f32, time_factor: f32) -> bool {
        if self.dead {
            return false;
        }
        self.since += dt;
        if self.since < TICK {
            return false;
        }
        self.condition.update(self.since * time_factor.max(0.0));
        self.since = 0.0;
        self.died()
    }

    /// Who hit it last: its killer, once it's dead (0xFFFF for nobody).
    pub fn killer(&self) -> u16 {
        u16::try_from(self.condition.last_hitter.min(0xFFFF)).unwrap_or(0xFFFF)
    }

    fn died(&mut self) -> bool {
        if self.condition.alive() {
            return false;
        }
        self.dead = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::game::combat::HitType;
    use noolith_data::ini::NoFiles;

    const GAME: &str = "[stalker]\nclass = AI_STL_S\ncondition_sect = stalker_condition\n\
        [stalker_condition]\nhealth_hit_part = 1.0\nbleeding_v = 0.1\nmin_wound_size = 0.01\n\
        [dog]\nclass = SM_DOG_S\n";

    fn game() -> Ini {
        Ini::parse(GAME, "", &NoFiles)
    }

    fn shot(power: f32) -> Hit {
        Hit {
            kind: HitType::FireWound,
            power,
            who: 0,
            bone: "bip01_spine".into(),
            ..Hit::default()
        }
    }

    #[test]
    fn a_stalker_is_human_and_a_monster_is_not() {
        let ini = game();
        assert_eq!(
            Health::load(&ini, "Stalker").map(|h| h.body_material),
            Some(HUMAN)
        );
        assert_eq!(
            Health::load(&ini, "dog").map(|h| h.body_material),
            Some(MEDIUM)
        );
        assert!(Health::load(&ini, "nobody").is_none());
        assert!(Health::load(&ini, "").is_none());
    }

    #[test]
    fn a_hit_hurts_and_enough_kills_once() {
        let ini = game();
        let mut health = Health::load(&ini, "stalker").expect("a stalker");
        assert!(!health.apply_hit(&shot(0.3)));
        assert!(health.condition.health < 1.0 && health.condition.alive());
        assert!(health.apply_hit(&shot(5.0)), "died of it");
        assert!(health.dead());
        assert_eq!(health.killer(), 0, "the actor shot it");
        // Dead, it dies no more.
        assert!(!health.apply_hit(&shot(5.0)));
        assert!(!health.update(10.0, TIME_FACTOR));
    }

    #[test]
    fn wounds_bleed_on_the_games_clock() {
        let ini = game();
        let mut health = Health::load(&ini, "stalker").expect("a stalker");
        health.apply_hit(&shot(0.2));
        let hurt = health.condition.health;
        // Less than a tick: nothing yet.
        assert!(!health.update(0.1, TIME_FACTOR));
        assert_eq!(health.condition.health, hurt);
        health.update(0.2, TIME_FACTOR);
        assert!(health.condition.health < hurt, "it bled");
    }

    #[test]
    fn a_faster_clock_bleeds_faster() {
        let ini = game();
        let bleed = |time_factor: f32| {
            let mut health = Health::load(&ini, "stalker").expect("a stalker");
            health.apply_hit(&shot(0.2));
            let hurt = health.condition.health;
            health.update(0.3, time_factor);
            hurt - health.condition.health
        };
        let (game, faster) = (bleed(TIME_FACTOR), bleed(TIME_FACTOR * 6.0));
        assert!(faster > game * 5.0, "{game} then {faster}");
    }

    #[test]
    fn one_dead_already_stays_dead() {
        let ini = game();
        let mut health = Health::load(&ini, "dog").expect("a dog");
        health.set_dead();
        assert!(health.dead() && !health.condition.alive());
        assert!(!health.apply_hit(&shot(1.0)));
    }
}
