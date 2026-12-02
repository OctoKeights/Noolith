//! Hits and what they do, as X-Ray's game works them out. The port of
//! `Converter/NoolithData/src/Game/Combat.cpp` (OpenXRay xrGame: Hit.h,
//! hit_immunity.cpp, damage_manager.cpp, BoneProtections.cpp,
//! CustomOutfit.cpp's `HitThroughArmor`, EntityCondition.cpp's `ConditionHit`
//! and Wound.cpp).
//!
//! It has the hit types, immunities, the bones' hit and wound scales, outfits'
//! and helmets' armour, wounds that bleed and close, and the health of anything
//! alive (stalkers, monsters; the actor's own condition is in `actor`, and uses
//! the same rules). The front end finds what was hit and which bone, and the
//! library works out the rest.

use crate::cpp::{Mt19937, clamp_f32, max_f32};
use crate::ini::{Ini, get_item, item_count};
use crate::text::{atof, lower, strtol};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

/// `ALife::EHitType`, in X-Ray's order (saves and scripts use the numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum HitType {
    Burn = 0,
    Shock,
    ChemicalBurn,
    Radiation,
    Telepatic,
    Wound,
    FireWound,
    Strike,
    Explosion,
    /// The knife's second attack.
    Wound2,
    LightBurn,
    PhysicStrike,
}

pub const HIT_TYPE_COUNT: usize = 12;

const HIT_TYPES: [HitType; HIT_TYPE_COUNT] = [
    HitType::Burn,
    HitType::Shock,
    HitType::ChemicalBurn,
    HitType::Radiation,
    HitType::Telepatic,
    HitType::Wound,
    HitType::FireWound,
    HitType::Strike,
    HitType::Explosion,
    HitType::Wound2,
    HitType::LightBurn,
    HitType::PhysicStrike,
];

const HIT_TYPE_NAMES: [&str; HIT_TYPE_COUNT] = [
    "burn",
    "shock",
    "chemical_burn",
    "radiation",
    "telepatic",
    "wound",
    "fire_wound",
    "strike",
    "explosion",
    "wound_2",
    "light_burn",
    "physic_strike",
];

impl HitType {
    /// Returns the hit type of a number (a save's, a script's), or `None` out of
    /// range.
    pub fn from_index(index: i32) -> Option<HitType> {
        usize::try_from(index)
            .ok()
            .and_then(|i| HIT_TYPES.get(i))
            .copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// `g_cafHitType2String`: "burn", "fire_wound", ...
pub fn hit_type_name(kind: HitType) -> &'static str {
    HIT_TYPE_NAMES[kind.index()]
}

/// `g_tfString2HitType`, with `Wound` for a name it doesn't know.
pub fn hit_type_from_name(name: &str) -> HitType {
    let n = lower(name);
    HIT_TYPE_NAMES
        .iter()
        .position(|&known| known == n)
        .map_or(HitType::Wound, |i| HIT_TYPES[i])
}

/// The game's difficulty (`egdNovice` .. `egdMaster`), for hit powers,
/// immunities and hit probabilities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum Difficulty {
    Novice = 0,
    #[default]
    Stalker,
    Veteran,
    Master,
}

pub const DIFFICULTY_COUNT: usize = 4;
const DIFFICULTIES: [Difficulty; DIFFICULTY_COUNT] = [
    Difficulty::Novice,
    Difficulty::Stalker,
    Difficulty::Veteran,
    Difficulty::Master,
];
const DIFFICULTY_NAMES: [&str; DIFFICULTY_COUNT] =
    ["gd_novice", "gd_stalker", "gd_veteran", "gd_master"];

impl Difficulty {
    pub fn from_index(index: i32) -> Option<Difficulty> {
        usize::try_from(index)
            .ok()
            .and_then(|i| DIFFICULTIES.get(i))
            .copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Returns "gd_novice", "gd_stalker", "gd_veteran" or "gd_master".
pub fn difficulty_name(d: Difficulty) -> &'static str {
    DIFFICULTY_NAMES[d.index()]
}

/// Returns the difficulty of a name, or Stalker for a name it doesn't know.
pub fn difficulty_from_name(name: &str) -> Difficulty {
    let n = lower(name);
    DIFFICULTY_NAMES
        .iter()
        .position(|&known| known == n)
        .map_or(Difficulty::Stalker, |i| DIFFICULTIES[i])
}

thread_local! {
    /// The game's random numbers (X-Ray's `::Random`): one stream per thread so
    /// parallel tests never race `seed_game_random`.
    static GAME_RANDOM: RefCell<Mt19937> = RefCell::new(Mt19937::new(0x5EED_1234));
}

fn with_game_random<T>(draw: impl FnOnce(&mut Mt19937) -> T) -> T {
    GAME_RANDOM.with(|random| draw(&mut random.borrow_mut()))
}

pub fn seed_game_random(seed: u32) {
    with_game_random(|random| random.seed(seed));
}

/// `Random.randF(from, to)`.
pub fn random_float(from: f32, to: f32) -> f32 {
    if to <= from {
        return from;
    }
    with_game_random(|random| random.uniform_f32(from, to))
}

/// `Random.randI(0, n)` (n > 0).
pub fn random_int(n: i32) -> i32 {
    if n <= 1 {
        return 0;
    }
    with_game_random(|random| random.uniform_below(n as u32)) as i32
}

/// `SHit`: one hit (a bullet, a knife, an anomaly's blow, an explosion).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub kind: HitType,
    pub power: f32,
    pub impulse: f32,
    /// The bullet's `k_ap` (fire wounds against armour).
    pub armor_piercing: f32,
    /// The bone hit (lower case), or "" for none (`BI_NONE`: the whole body).
    pub bone: String,
    pub direction: [f32; 3],
    /// The hitter's object id (0xFFFF for none).
    pub who: u32,
    pub weapon: u32,
    /// True for the first, aimed bullet (the bones' aim scale).
    pub aim_bullet: bool,
    pub add_wound: bool,
}

impl Default for Hit {
    fn default() -> Self {
        Hit {
            kind: HitType::FireWound,
            power: 0.0,
            impulse: 0.0,
            armor_piercing: 0.0,
            bone: String::new(),
            direction: [0.0, 0.0, 1.0],
            who: 0xFFFF,
            weapon: 0xFFFF,
            aim_bullet: false,
            add_wound: true,
        }
    }
}

fn number(text: &str) -> f32 {
    atof(text) as f32
}

fn read_float(ini: &Ini, section: &str, line: &str, fallback: f32) -> f32 {
    ini.read_string(section, line).map_or(fallback, number)
}

/// hit_immunity.cpp's table: the line for each hit type (physic strike's is
/// optional).
const IMMUNITY_LINES: [(HitType, &str); 11] = [
    (HitType::Burn, "burn_immunity"),
    (HitType::Strike, "strike_immunity"),
    (HitType::Shock, "shock_immunity"),
    (HitType::Wound, "wound_immunity"),
    (HitType::Radiation, "radiation_immunity"),
    (HitType::Telepatic, "telepatic_immunity"),
    (HitType::ChemicalBurn, "chemical_burn_immunity"),
    (HitType::Explosion, "explosion_immunity"),
    (HitType::FireWound, "fire_wound_immunity"),
    (HitType::LightBurn, "burn_immunity"),
    (HitType::PhysicStrike, "physic_strike_wound_immunity"),
];

/// `WOUND_MAX`.
const WOUND_MAX: f32 = 10.0;

/// `CHitImmunity`: a multiplier per hit type (1 for no immunity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Immunities {
    pub k: [f32; HIT_TYPE_COUNT],
}

impl Default for Immunities {
    fn default() -> Self {
        Immunities {
            k: [1.0; HIT_TYPE_COUNT],
        }
    }
}

impl Immunities {
    pub fn get(&self, kind: HitType) -> f32 {
        self.k[kind.index()]
    }

    /// `LoadImmunities`: `burn_immunity`, `strike_immunity`, ... from a section
    /// (`invert` for Shadow of Chernobyl's artefacts). X-Ray asserts on the
    /// required ones, and a missing line keeps 1.
    pub fn load(&mut self, ini: &Ini, section: &str, invert: bool) {
        if !ini.section_exist(section) {
            return;
        }
        for (kind, line) in IMMUNITY_LINES {
            if let Some(v) = ini.read_string(section, line) {
                let value = number(v);
                self.k[kind.index()] = if invert { 1.0 - value } else { value };
            }
        }
    }

    pub fn add(&mut self, ini: &Ini, section: &str, invert: bool) {
        if !ini.section_exist(section) {
            return;
        }
        for (kind, line) in IMMUNITY_LINES {
            if let Some(v) = ini.read_string(section, line) {
                let value = number(v);
                self.k[kind.index()] += if invert { 1.0 - value } else { value };
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DamageBone {
    hit: f32,
    wound: f32,
    aim: f32,
    anim: i32,
}

/// `CDamageManager`: how much a hit on each bone counts (a damage section: bone
/// = hit_scale, anim, wound_scale[, aim_scale]).
#[derive(Clone, Debug, PartialEq)]
pub struct BoneDamage {
    default_hit: f32,
    default_wound: f32,
    bones: BTreeMap<String, DamageBone>,
}

impl Default for BoneDamage {
    fn default() -> Self {
        BoneDamage {
            default_hit: 1.0,
            default_wound: 1.0,
            bones: BTreeMap::new(),
        }
    }
}

impl BoneDamage {
    pub fn load(&mut self, ini: &Ini, section: &str) {
        *self = BoneDamage::default();
        let Some(s) = ini.find_section(section) else {
            return;
        };
        if let Some(d) = s.find("default") {
            self.default_hit = number(&get_item(&d.value, 0, ','));
            self.default_wound = number(&get_item(&d.value, 2, ','));
        }
        for line in &s.data {
            if line.name == "default" || !line.has_value {
                continue;
            }
            let hit = number(&get_item(&line.value, 0, ','));
            let bone = DamageBone {
                hit,
                anim: strtol(&get_item(&line.value, 1, ',')).0,
                wound: number(&get_item(&line.value, 2, ',')),
                aim: if item_count(&line.value, ',') >= 4 {
                    number(&get_item(&line.value, 3, ','))
                } else {
                    hit
                },
            };
            self.bones.insert(lower(&line.name), bone);
        }
    }

    /// `HitScale`: returns the hit and wound scales of a bone ("" for none).
    pub fn scale(&self, bone: &str, aim_bullet: bool) -> (f32, f32) {
        if bone.is_empty() {
            return (self.default_hit, self.default_wound);
        }
        let Some(known) = lookup_bone_ascii(&self.bones, bone) else {
            return (self.default_hit, self.default_wound);
        };
        let mut scale = if aim_bullet { known.aim } else { 0.0 };
        if !aim_bullet || scale == 0.0 {
            scale = known.hit;
        }
        (scale, known.wound)
    }

    /// Returns the bone's hit animation index (-1 for none).
    pub fn anim_index(&self, bone: &str) -> i32 {
        lookup_bone_ascii(&self.bones, bone).map_or(-1, |known| known.anim)
    }
}

/// Zero-allocation stack ASCII lowercasing lookup into a `BTreeMap<String, V>`.
fn lookup_bone_ascii<'a, V>(map: &'a BTreeMap<String, V>, bone: &str) -> Option<&'a V> {
    if bone.is_ascii() && bone.len() <= 64 {
        let mut buf = [0u8; 64];
        for (i, b) in bone.bytes().enumerate() {
            buf[i] = b.to_ascii_lowercase();
        }
        let s = std::str::from_utf8(&buf[..bone.len()]).ok()?;
        map.get(s)
    } else {
        map.get(&lower(bone))
    }
}

/// Which of X-Ray's rules a bullet meets the armour by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArmorFormula {
    /// `hit_fraction_actor`, Call of Pripyat.
    ActorCop,
    /// `hit_fraction_actor` with `fire_wound_protection`, Clear Sky.
    ActorCs,
    /// `hit_fraction_npc`.
    Npc,
    /// `hit_fraction`.
    #[default]
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ProtectedBone {
    koeff: f32,
    armor: f32,
    pass_bullet: bool,
}

impl Default for ProtectedBone {
    fn default() -> Self {
        ProtectedBone {
            koeff: 1.0,
            armor: 0.0,
            pass_bullet: false,
        }
    }
}

/// `SBoneProtections`: an outfit's or helmet's armour per bone
/// (`bones_koeff_protection`).
#[derive(Clone, Debug, PartialEq)]
pub struct BoneProtections {
    pub hit_fraction: f32,
    pub formula: ArmorFormula,
    defaults: ProtectedBone,
    bones: BTreeMap<String, ProtectedBone>,
}

impl Default for BoneProtections {
    fn default() -> Self {
        BoneProtections {
            hit_fraction: 0.1,
            formula: ArmorFormula::Plain,
            defaults: ProtectedBone::default(),
            bones: BTreeMap::new(),
        }
    }
}

impl BoneProtections {
    pub fn load(&mut self, ini: &Ini, section: &str) {
        self.defaults = ProtectedBone::default();
        self.bones.clear();
        let Some(s) = ini.find_section(section) else {
            return;
        };
        if self.formula != ArmorFormula::ActorCop && self.formula != ArmorFormula::ActorCs {
            if let Some(f) = s.find("hit_fraction_npc") {
                self.formula = ArmorFormula::Npc;
                self.hit_fraction = number(&f.value);
            } else if let Some(f) = s.find("hit_fraction") {
                self.formula = ArmorFormula::Plain;
                self.hit_fraction = number(&f.value);
            }
        }
        for line in &s.data {
            if line.name == "hit_fraction" || line.name == "hit_fraction_npc" || !line.has_value {
                continue;
            }
            let bone = ProtectedBone {
                koeff: number(&get_item(&line.value, 0, ',')),
                armor: number(&get_item(&line.value, 1, ',')),
                pass_bullet: number(&get_item(&line.value, 2, ',')) > 0.5,
            };
            if line.name == "default" {
                self.defaults = bone;
            } else {
                self.bones.insert(lower(&line.name), bone);
            }
        }
    }

    fn of(&self, bone: &str) -> &ProtectedBone {
        lookup_bone_ascii(&self.bones, bone).unwrap_or(&self.defaults)
    }

    pub fn protection(&self, bone: &str) -> f32 {
        self.of(bone).koeff
    }

    /// Returns a bone's armour. Under 0, the bone has none.
    pub fn armor(&self, bone: &str) -> f32 {
        self.of(bone).armor
    }

    pub fn pass_bullet(&self, bone: &str) -> bool {
        self.of(bone).pass_bullet
    }
}

/// A bullet against a bone's armour, where the armour is the body's own (a
/// stalker's visual's `bones_protection_sect`, `CAI_Stalker::Hit`): Call of
/// Pripyat's `hit_fraction_npc` rule, or else Clear Sky's.
pub fn bone_armor_hit(
    bones: &BoneProtections,
    hit_power: f32,
    bone: &str,
    ap: f32,
    add_wound: &mut bool,
) -> f32 {
    let bone_armor = bones.armor(bone);
    if bones.formula == ArmorFormula::Npc {
        // Call of Pripyat (`CAI_Stalker::Hit`): bones without armour take the whole
        // hit.
        if bone_armor.abs() <= 1e-6 {
            return hit_power;
        }
        if ap > bone_armor {
            return hit_power * max_f32((ap - bone_armor) / ap, bones.hit_fraction);
        }
        *add_wound = false;
        return hit_power * bones.hit_fraction;
    }
    // Clear Sky.
    if ap > 1e-6 && ap > bone_armor {
        return max_f32(hit_power * (ap - bone_armor) / ap, bones.hit_fraction);
    }
    *add_wound = false;
    hit_power * bones.hit_fraction
}

/// `CCustomOutfit` or `CHelmet` as armour: its protections and condition.
#[derive(Clone, Debug, PartialEq)]
pub struct Armor {
    pub section: String,
    pub protection: [f32; HIT_TYPE_COUNT],
    pub bones: BoneProtections,
    pub condition: f32,
    pub power_loss: f32,
    /// How the armour itself wears (its immunities: the outfit's condition loss per
    /// hit).
    pub wear: Immunities,
}

impl Default for Armor {
    fn default() -> Self {
        Armor {
            section: String::new(),
            protection: [0.0; HIT_TYPE_COUNT],
            bones: BoneProtections::default(),
            condition: 1.0,
            power_loss: 1.0,
            wear: Immunities::default(),
        }
    }
}

impl Armor {
    /// Reads an outfit or helmet section (`CCustomOutfit::Load`,
    /// `ReloadBonesProtection`).
    pub fn load(&mut self, ini: &Ini, s: &str) {
        self.section = s.to_string();
        self.protection = [0.0; HIT_TYPE_COUNT];
        for (kind, line) in [
            (HitType::Burn, "burn_protection"),
            (HitType::Strike, "strike_protection"),
            (HitType::Shock, "shock_protection"),
            (HitType::Wound, "wound_protection"),
            (HitType::Radiation, "radiation_protection"),
            (HitType::Telepatic, "telepatic_protection"),
            (HitType::ChemicalBurn, "chemical_burn_protection"),
            (HitType::Explosion, "explosion_protection"),
            (HitType::FireWound, "fire_wound_protection"),
        ] {
            self.protection[kind.index()] = read_float(ini, s, line, 0.0);
        }
        self.protection[HitType::PhysicStrike.index()] = read_float(
            ini,
            s,
            "physic_strike_protection",
            self.protection[HitType::Strike.index()],
        );
        self.protection[HitType::LightBurn.index()] = self.protection[HitType::Burn.index()];
        self.protection[HitType::Wound2.index()] = self.protection[HitType::Wound.index()];

        self.bones = BoneProtections::default();
        if let Some(fraction) = ini.read_string(s, "hit_fraction_actor") {
            self.bones.hit_fraction = number(fraction);
            // Clear Sky's outfits have `fire_wound_protection` too, and Call of Pripyat's
            // don't (`CCustomOutfit::Load`).
            self.bones.formula = if ini.line_exist(s, "fire_wound_protection") {
                ArmorFormula::ActorCs
            } else {
                ArmorFormula::ActorCop
            };
        }
        if let Some(bones_section) = ini.read_string(s, "bones_koeff_protection") {
            self.bones.load(ini, bones_section);
        }
        self.power_loss = clamp_f32(read_float(ini, s, "power_loss", 1.0), 0.0, 1.0);
        self.wear = Immunities::default();
        if let Some(immunities) = ini.read_string(s, "immunities_sect") {
            self.wear.load(ini, immunities, false);
        }
    }

    /// `HitThroughArmor`: returns what gets through, and wounds stop when a bullet
    /// doesn't. The armour wears (its condition).
    pub fn hit_through(
        &mut self,
        hit_power: f32,
        bone: &str,
        ap: f32,
        add_wound: &mut bool,
        kind: HitType,
    ) -> f32 {
        let mut result = hit_power;
        let protection = self.protection[kind.index()] * self.condition;
        match self.bones.formula {
            ArmorFormula::ActorCs => {
                if kind == HitType::FireWound {
                    let bone_armor = self.bones.armor(bone) * self.condition;
                    if ap > 1e-6 && ap > bone_armor {
                        result *= (ap - bone_armor) / ap;
                        if result < self.bones.hit_fraction {
                            result = self.bones.hit_fraction;
                        }
                        result = max_f32(result, 0.0);
                    } else {
                        result *= self.bones.hit_fraction;
                        *add_wound = false;
                    }
                } else {
                    result *= 1.0 - protection;
                    result = max_f32(result, 0.0);
                }
            }
            ArmorFormula::Npc | ArmorFormula::Plain => {
                if kind == HitType::FireWound {
                    result = bone_armor_hit(&self.bones, result, bone, ap, add_wound);
                } else {
                    result = max_f32(0.0, result - protection);
                }
            }
            ArmorFormula::ActorCop => {
                if kind == HitType::FireWound {
                    let bone_armor = self.bones.armor(bone);
                    // A bone with armour under 0 has none. Pierced, the whole hit goes through in a
                    // single-player game (`CCustomOutfit::HitThroughArmor`).
                    if (bone_armor.is_nan() || bone_armor >= 0.0)
                        && ap
                            .partial_cmp(&(bone_armor * self.condition))
                            .is_none_or(Ordering::is_le)
                    {
                        result *= self.bones.hit_fraction;
                        *add_wound = false;
                    }
                } else {
                    let one = if matches!(
                        kind,
                        HitType::Strike | HitType::Wound | HitType::Wound2 | HitType::Explosion
                    ) {
                        1.0
                    } else {
                        0.1
                    };
                    result = max_f32(0.0, result - protection * one);
                }
            }
        }
        // The armour wears with the hit (`CCustomOutfit::Hit`).
        self.condition = clamp_f32(self.condition - hit_power * self.wear.get(kind), 0.0, 1.0);
        result
    }
}

/// `CWound`: one bone's wound (its size per hit type).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wound {
    pub bone: String,
    pub size: [f32; HIT_TYPE_COUNT],
}

impl Wound {
    pub fn total(&self) -> f32 {
        self.size.iter().fold(0.0, |total, s| total + s)
    }

    /// Returns the wound plus the fire wound.
    pub fn blood(&self) -> f32 {
        self.size[HitType::Wound.index()] + self.size[HitType::FireWound.index()]
    }
}

/// The list of wounds an entity bleeds from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wounds {
    pub list: Vec<Wound>,
}

impl Wounds {
    /// `AddWound`: a new wound on the bone, or a bigger one (the size randomised
    /// 0.5..1.5, as X-Ray does).
    pub fn add(&mut self, hit_power: f32, kind: HitType, bone: &str) {
        let b = lower(bone);
        let at = match self.list.iter().position(|w| w.bone == b) {
            Some(at) => at,
            None => {
                self.list.push(Wound {
                    bone: b,
                    size: [0.0; HIT_TYPE_COUNT],
                });
                self.list.len() - 1
            }
        };
        let s = &mut self.list[at].size[kind.index()];
        *s = clamp_f32(*s + hit_power * random_float(0.5, 1.5), 0.0, WOUND_MAX);
    }

    /// `BleedingSpeed`: returns the wounds' average size.
    pub fn bleeding_speed(&self) -> f32 {
        if self.list.is_empty() {
            return 0.0;
        }
        self.list.iter().fold(0.0, |total, w| total + w.total()) / self.list.len() as f32
    }

    /// `ChangeBleeding`: every wound closes by the amount, and ones smaller than
    /// `min_size` are gone.
    pub fn heal(&mut self, amount: f32, min_size: f32) {
        for w in &mut self.list {
            if w.total() <= 0.0 {
                w.size = [0.0; HIT_TYPE_COUNT];
                continue;
            }
            for s in &mut w.size {
                *s -= amount;
                if *s < min_size {
                    *s = 0.0;
                }
            }
        }
        // Not "over 0": a size that is not a number stays.
        self.list.retain(|w| {
            let total = w.total();
            total.is_nan() || total > 0.0
        });
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// What one hit does to a condition (`CEntityCondition::ConditionHit`), before
/// it's applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitEffect {
    /// The health lost.
    pub health: f32,
    /// The stamina lost.
    pub power: f32,
    /// The radiation taken.
    pub radiation: f32,
    /// The psy health lost.
    pub psy_health: f32,
    /// A wound to add (0 for none).
    pub wound_size: f32,
    pub hit_scale: f32,
    pub wound_scale: f32,
}

impl Default for HitEffect {
    fn default() -> Self {
        HitEffect {
            health: 0.0,
            power: 0.0,
            radiation: 0.0,
            psy_health: 0.0,
            wound_size: 0.0,
            hit_scale: 1.0,
            wound_scale: 1.0,
        }
    }
}

/// The rules of a condition: the parts of a hit that go to health and stamina,
/// and wounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConditionRules {
    pub health_hit_part: f32,
    pub power_hit_part: f32,
    pub min_wound_size: f32,
    pub immunities: Immunities,
    // Boosters (the actor's): immunities taken off, with protections taken off
    // first.
    pub boost_immunity: [f32; HIT_TYPE_COUNT],
    pub boost_protection: [f32; HIT_TYPE_COUNT],
}

impl Default for ConditionRules {
    fn default() -> Self {
        ConditionRules {
            health_hit_part: 1.0,
            power_hit_part: 0.5,
            min_wound_size: 0.0,
            immunities: Immunities::default(),
            boost_immunity: [0.0; HIT_TYPE_COUNT],
            boost_protection: [0.0; HIT_TYPE_COUNT],
        }
    }
}

/// `CEntityAlive::Hit` + `CEntityCondition::ConditionHit`: the bone's scales,
/// the armour (outfit then helmet, either may be missing), the immunities, what
/// goes to health, stamina, radiation and psy health, and the wound. `alive`:
/// wounds only open on the living.
pub fn compute_hit(
    hit: &Hit,
    rules: &ConditionRules,
    bones: Option<&BoneDamage>,
    outfit: Option<&mut Armor>,
    helmet: Option<&mut Armor>,
    alive: bool,
) -> HitEffect {
    let mut e = HitEffect::default();
    let kind = if hit.kind == HitType::Wound2 {
        HitType::Wound
    } else {
        hit.kind
    }; // CEntityAlive::Hit
    if let Some(bones) = bones {
        (e.hit_scale, e.wound_scale) = bones.scale(&hit.bone, hit.aim_bullet);
    }

    let mut add_wound = hit.add_wound;
    let mut power = hit.power;
    if let Some(outfit) = outfit {
        power = outfit.hit_through(power, &hit.bone, hit.armor_piercing, &mut add_wound, kind);
    }
    if let Some(helmet) = helmet {
        power = helmet.hit_through(power, &hit.bone, hit.armor_piercing, &mut add_wound, kind);
    }

    let t = kind.index();
    let immune = |of: HitType| rules.immunities.get(of) - rules.boost_immunity[of.index()];
    match kind {
        HitType::Telepatic => {
            power = max_f32(0.0, power - rules.boost_protection[t]) * immune(kind);
            e.psy_health = power;
            e.health = power * rules.health_hit_part;
            e.power = power * rules.power_hit_part;
            add_wound = false;
        }
        HitType::LightBurn | HitType::Burn => {
            power *= immune(HitType::Burn);
            e.health = power * rules.health_hit_part * e.hit_scale;
            e.power = power * rules.power_hit_part;
            add_wound = false;
        }
        HitType::ChemicalBurn => {
            power = max_f32(0.0, power - rules.boost_protection[t]) * immune(kind);
            e.health = power * rules.health_hit_part;
            e.power = power * rules.power_hit_part;
            add_wound = false;
        }
        HitType::Shock => {
            power *= immune(kind);
            e.health = power * rules.health_hit_part;
            e.power = power * rules.power_hit_part;
            add_wound = false;
        }
        HitType::Radiation => {
            power = max_f32(0.0, power - rules.boost_protection[t]) * immune(kind);
            e.radiation = power;
            return e; // no wound, no health at once
        }
        HitType::Explosion => {
            power *= immune(kind);
            e.health = power * rules.health_hit_part;
            e.power = power * rules.power_hit_part;
        }
        HitType::Strike | HitType::PhysicStrike => {
            power *= immune(kind);
            e.health = power * rules.health_hit_part;
            e.power = power * rules.power_hit_part;
            add_wound = false;
        }
        HitType::FireWound | HitType::Wound | HitType::Wound2 => {
            power *= immune(kind);
            e.health = power * rules.health_hit_part * e.hit_scale;
            e.power = power * rules.power_hit_part;
        }
    }
    if add_wound && alive {
        e.wound_size = power * e.wound_scale;
    }
    e
}

/// `CEntityCondition` for something alive that isn't the actor (a stalker, a
/// monster): health, stamina, radiation, psy health, morale and wounds, which
/// hits and the game's time change.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityCondition {
    pub health: f32,
    pub power: f32,
    pub radiation: f32,
    pub psy_health: f32,
    pub morale: f32,
    pub wounds: Wounds,
    pub rules: ConditionRules,
    pub bones: BoneDamage,
    // `SConditionChangeV`.
    pub radiation_v: f32,
    pub radiation_health_v: f32,
    pub morale_v: f32,
    pub psy_health_v: f32,
    pub bleeding_v: f32,
    pub wound_incarnation_v: f32,
    pub health_restore_v: f32,
    // Two hits to die (`killing_hit_treshold`, `last_chance_health`,
    // `invulnerable_time`).
    pub kill_hit_threshold: f32,
    pub last_chance_health: f32,
    pub invulnerable_time: f32,
    pub last_hitter: u32,
    /// A stalker's own bone armour (its visual's `bones_protection_sect`), if it
    /// has one.
    pub bone_armor: Option<Rc<BoneProtections>>,
    /// `m_fRankImmunity`: hits on a stalker scale with its rank
    /// (`ranks_properties`).
    pub rank_immunity: f32,
    invulnerable_left: f32,
}

impl Default for EntityCondition {
    fn default() -> Self {
        EntityCondition {
            health: 1.0,
            power: 1.0,
            radiation: 0.0,
            psy_health: 1.0,
            morale: 1.0,
            wounds: Wounds::default(),
            rules: ConditionRules::default(),
            bones: BoneDamage::default(),
            radiation_v: 0.0,
            radiation_health_v: 0.0,
            morale_v: 0.0,
            psy_health_v: 0.0,
            bleeding_v: 0.0,
            wound_incarnation_v: 0.0,
            health_restore_v: 0.0,
            kill_hit_threshold: 0.0,
            last_chance_health: 0.0,
            invulnerable_time: 0.0,
            last_hitter: 0xFFFF,
            bone_armor: None,
            rank_immunity: 1.0,
            invulnerable_left: 0.0,
        }
    }
}

impl EntityCondition {
    /// Reads the entity's section: its `condition_sect` (rates, hit parts),
    /// `immunities_sect` and damage (bone scales).
    pub fn load(&mut self, ini: &Ini, entity_section: &str) {
        let section = ini
            .read_string(entity_section, "condition_sect")
            .unwrap_or(entity_section);
        self.rules = ConditionRules::default();
        self.rules.health_hit_part = read_float(ini, section, "health_hit_part", 1.0);
        self.rules.power_hit_part = read_float(ini, section, "power_hit_part", 0.5);
        self.rules.min_wound_size = read_float(ini, section, "min_wound_size", 0.0);
        self.kill_hit_threshold = read_float(ini, section, "killing_hit_treshold", 0.0);
        self.last_chance_health = read_float(ini, section, "last_chance_health", 0.0);
        self.invulnerable_time = read_float(ini, section, "invulnerable_time", 0.0) / 1000.0;
        self.radiation_v = read_float(ini, section, "radiation_v", 0.0);
        self.radiation_health_v = read_float(ini, section, "radiation_health_v", 0.0);
        self.morale_v = read_float(ini, section, "morale_v", 0.0);
        self.psy_health_v = read_float(ini, section, "psy_health_v", 0.0);
        self.bleeding_v = read_float(ini, section, "bleeding_v", 0.0);
        self.wound_incarnation_v = read_float(ini, section, "wound_incarnation_v", 0.0);
        self.health_restore_v = read_float(ini, section, "health_restore_v", 0.0);
        if let Some(immunities) = ini.read_string(entity_section, "immunities_sect") {
            self.rules.immunities.load(ini, immunities, false);
        }
        if let Some(damage) = ini.read_string(entity_section, "damage") {
            self.bones.load(ini, damage);
        }
        self.health = 1.0;
        self.power = 1.0;
        self.psy_health = 1.0;
        self.morale = 1.0;
        self.radiation = 0.0;
        self.wounds.clear();
    }

    pub fn alive(&self) -> bool {
        self.health > 0.0
    }

    pub fn bleeding_speed(&self) -> f32 {
        self.wounds.bleeding_speed()
    }

    /// Takes a hit (with what it wears, either may be missing). Returns what it
    /// did.
    pub fn apply_hit(
        &mut self,
        hit: &Hit,
        outfit: Option<&mut Armor>,
        helmet: Option<&mut Armor>,
    ) -> HitEffect {
        let alive = self.alive();
        let mut h = hit.clone();
        h.power *= self.rank_immunity;
        if let Some(bone_armor) = self
            .bone_armor
            .as_ref()
            .filter(|_| h.kind == HitType::FireWound)
        {
            h.power = bone_armor_hit(
                bone_armor,
                h.power,
                &h.bone,
                h.armor_piercing,
                &mut h.add_wound,
            );
        }
        let e = compute_hit(&h, &self.rules, Some(&self.bones), outfit, helmet, alive);
        if !alive {
            return e;
        }
        self.last_hitter = hit.who;
        if e.wound_size > 0.0 {
            self.wounds.add(
                e.wound_size,
                if hit.kind == HitType::Wound2 {
                    HitType::Wound
                } else {
                    hit.kind
                },
                &hit.bone,
            );
        }
        // `UpdateCondition`'s two-hits death: a killing hit from above the threshold
        // leaves the last chance.
        if self.invulnerable_left <= 0.0 {
            if self.health > self.kill_hit_threshold
                && self.health - e.health < 0.0
                && self.kill_hit_threshold > 0.0
            {
                self.health = self.last_chance_health;
                self.invulnerable_left = self.invulnerable_time;
            } else {
                self.health -= e.health;
            }
        }
        self.power -= e.power;
        self.radiation += e.radiation;
        self.psy_health -= e.psy_health;
        self.health = clamp_f32(self.health, 0.0, 1.0);
        self.power = clamp_f32(self.power, 0.0, 1.0);
        self.radiation = clamp_f32(self.radiation, 0.0, 1.0);
        self.psy_health = clamp_f32(self.psy_health, 0.0, 1.0);
        e
    }

    /// `dt` seconds of the game's clock go by: bleeding, radiation and restoring.
    pub fn update(&mut self, dt: f32) {
        if !self.alive() || dt <= 0.0 {
            return;
        }
        self.invulnerable_left = max_f32(0.0, self.invulnerable_left - dt);
        // `UpdateHealth`: bleeding, restoring, and wounds closing.
        let mut delta_health =
            -self.wounds.bleeding_speed() * dt * self.bleeding_v + dt * self.health_restore_v;
        self.wounds
            .heal(self.wound_incarnation_v * dt, self.rules.min_wound_size);
        // `UpdateRadiation`.
        if self.radiation > 0.0 {
            self.radiation -= self.radiation_v * dt;
            delta_health -= self.radiation_health_v * self.radiation * dt;
        }
        self.psy_health += self.psy_health_v * dt;
        if self.morale < 1.0 {
            self.morale += self.morale_v * dt;
        }
        self.health = clamp_f32(self.health + delta_health, 0.0, 1.0);
        self.radiation = clamp_f32(self.radiation, 0.0, 1.0);
        self.psy_health = clamp_f32(self.psy_health, 0.0, 1.0);
        self.morale = clamp_f32(self.morale, 0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    /// The part of the C++ tests' `TestCombat` that is this module's.
    #[test]
    fn combat() {
        let ini = Ini::parse(
            "[actor_immunities_gd_stalker]\nburn_immunity = 0.7\nstrike_immunity = 0.5\nshock_immunity = 0.7\nwound_immunity = 0.15\nradiation_immunity = 0.7\n\
             telepatic_immunity = 0.7\nchemical_burn_immunity = 0.7\nexplosion_immunity = 0.15\nfire_wound_immunity = 0.5\n\
             [stalker_damage]\ndefault = 1.0, -1, 1.0\nbip01_head = 4, 0, 1.0, 3\nbip01_l_hand = 0.1, -1, 0.2\n\
             [outfit_bones]\nhit_fraction_actor = 0.1\ndefault = 0, 0.05, 0\nbip01_head = 0, 0.0, 0\n\
             [stalker_outfit]\nclass = E_STLK\ninv_grid_x = 0\nslot = 6\nburn_protection = 0.1\nstrike_protection = 0.2\nshock_protection = 0.1\nwound_protection = 0.3\n\
             radiation_protection = 0.1\ntelepatic_protection = 0\nchemical_burn_protection = 0.1\nexplosion_protection = 0.2\nhit_fraction_actor = 0.1\n\
             bones_koeff_protection = outfit_bones\npower_loss = 0.5\nimmunities_sect = outfit_immunities\n\
             [outfit_immunities]\nburn_immunity = 0.01\nstrike_immunity = 0.01\nshock_immunity = 0.01\nwound_immunity = 0.01\nradiation_immunity = 0.01\n\
             telepatic_immunity = 0.01\nchemical_burn_immunity = 0.01\nexplosion_immunity = 0.01\nfire_wound_immunity = 0.01\n",
            "",
            &NoFiles,
        );

        // Hit type names.
        assert!(
            hit_type_from_name("fire_wound") == HitType::FireWound
                && hit_type_name(HitType::ChemicalBurn) == "chemical_burn"
                && hit_type_from_name("wound_2") == HitType::Wound2
        );
        assert!(
            hit_type_from_name("nothing") == HitType::Wound
                && HitType::from_index(11) == Some(HitType::PhysicStrike)
                && HitType::from_index(12).is_none()
        );
        assert!(
            difficulty_from_name("GD_MASTER") == Difficulty::Master
                && difficulty_name(Difficulty::Novice) == "gd_novice"
                && difficulty_from_name("x") == Difficulty::Stalker
        );
        // Immunities (light burn as burn, and physic strike optional).
        let mut imm = Immunities::default();
        imm.load(&ini, "actor_immunities_gd_stalker", false);
        assert!(
            imm.get(HitType::FireWound) == 0.5
                && imm.get(HitType::LightBurn) == 0.7
                && imm.get(HitType::PhysicStrike) == 1.0
        );

        // A head shot counts four times, the aimed first bullet uses the bone's aim
        // scale, and other bones the defaults.
        let mut bones = BoneDamage::default();
        bones.load(&ini, "stalker_damage");
        assert_eq!(bones.scale("bip01_head", false), (4.0, 1.0));
        assert_eq!(bones.scale("bip01_head", true).0, 3.0);
        assert!(
            bones.scale("bip01_spine", false) == (1.0, 1.0)
                && bones.anim_index("bip01_head") == 0
                && bones.anim_index("bip01_spine") == -1
        );

        // Wounds per bone, and they close.
        let mut w = Wounds::default();
        w.add(0.2, HitType::FireWound, "bip01_spine");
        w.add(0.2, HitType::FireWound, "BIP01_SPINE");
        w.add(0.1, HitType::Wound, "bip01_head");
        assert!(
            w.list.len() == 2 && w.bleeding_speed() > 0.0 && w.list[0].blood() == w.list[0].total()
        );
        w.heal(10.0, 0.0256);
        assert!(w.is_empty() && w.bleeding_speed() == 0.0);

        // A stalker hit in the head by a rifle bullet: health hit part 1, head x4. A
        // second one kills.
        let mut npc = EntityCondition::default();
        npc.rules
            .immunities
            .load(&ini, "actor_immunities_gd_stalker", false);
        npc.bones = bones;
        let head = Hit {
            kind: HitType::FireWound,
            power: 0.31,
            bone: "bip01_head".to_string(),
            ..Hit::default()
        };
        let e = npc.apply_hit(&head, None, None);
        assert!(
            (e.health - 0.31 * 0.5 * 4.0).abs() < 1e-4
                && npc.health < 0.4
                && !npc.wounds.is_empty()
        );
        npc.apply_hit(&head, None, None);
        assert!(!npc.alive() && npc.last_hitter == 0xFFFF);
        // Bone armour (`hit_fraction_npc`): with no bone armour, the whole hit.
        let armour = BoneProtections {
            formula: ArmorFormula::Npc,
            hit_fraction: 0.1,
            ..BoneProtections::default()
        };
        let mut wound = true;
        assert!(bone_armor_hit(&armour, 1.0, "bip01_spine", 0.5, &mut wound) == 1.0 && wound);

        // Armour: Call of Pripyat's actor outfit.
        let mut outfit = Armor::default();
        outfit.load(&ini, "stalker_outfit");
        assert!(
            outfit.bones.formula == ArmorFormula::ActorCop
                && outfit.bones.hit_fraction == 0.1
                && outfit.power_loss == 0.5
        );
        // A bullet the armour stops does a tenth, with no wound, and the outfit wears.
        let mut add = true;
        let stopped = outfit.hit_through(1.0, "bip01_spine", 0.01, &mut add, HitType::FireWound);
        assert!((stopped - 0.1).abs() < 1e-5 && !add && outfit.condition < 1.0);
        // A piercing bullet goes through whole.
        add = true;
        assert!(
            outfit.hit_through(1.0, "bip01_spine", 0.45, &mut add, HitType::FireWound) == 1.0
                && add
        );
        // Protection takes a blow's part off.
        let struck = outfit.hit_through(1.0, "bip01_spine", 0.0, &mut add, HitType::Strike);
        assert!(struck < 1.0 && struck > 0.7);
    }

    #[test]
    fn the_games_random_numbers() {
        // Other tests draw from the same stream, so only what holds whatever came
        // before.
        assert_eq!(random_float(2.0, 2.0), 2.0);
        assert_eq!(random_float(3.0, 1.0), 3.0);
        assert_eq!(random_int(1), 0);
        assert_eq!(random_int(-5), 0);
        for _ in 0..200 {
            assert!((0..7).contains(&random_int(7)));
            assert!((0.5..1.5).contains(&random_float(0.5, 1.5)));
        }
    }
}
