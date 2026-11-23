//! Characters. The port of `Converter/NoolithData/src/Game/Characters.cpp`
//! (OpenXRay xrGame: `CSpecificCharacter`, `CCharacterInfo`,
//! `CSE_ALifeTraderAbstract::specific_character`, `CHARACTER_COMMUNITY` and the
//! community relations).
//!
//! It has the specific characters and the character profiles of
//! configs/gameplay, the choice of a character for a profile, and the
//! communities with how each stands toward the others.

use crate::ini::{Ini, get_item, item_count};
use crate::text::{lower, strtol, trim};
use crate::ui::xml::{XmlNode, XmlReader};
use std::collections::BTreeMap;

/// `NO_RANK`.
pub const NO_RANK: i32 = -2_147_483_647;
/// `NO_REPUTATION`.
pub const NO_REPUTATION: i32 = -2_147_483_647;
/// `RANK_DELTA`.
const RANK_DELTA: i32 = 10;
/// `REPUTATION_DELTA`.
const REPUTATION_DELTA: i32 = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct SpecificCharacter {
    pub id: String,
    /// A string table id ("st_..._name", or `GENERATE_NAME_<set>`).
    pub name: String,
    pub icon: String,
    pub bio: String,
    pub classes: Vec<String>,
    pub community: String,
    pub rank: i32,
    pub reputation: i32,
    pub visual: String,
    /// Ini text ("[spawn]\n...").
    pub supplies: String,
    pub start_dialog: String,
    pub actor_dialogs: Vec<String>,
    pub terrain_section: String,
    pub sound_config: String,
    pub npc_config: String,
    pub money_min: i32,
    pub money_max: i32,
    pub money_infinite: bool,
    pub no_random: bool,
    pub default_for_community: bool,
    pub mechanic_mode: bool,
}

impl Default for SpecificCharacter {
    fn default() -> Self {
        SpecificCharacter {
            id: String::new(),
            name: String::new(),
            icon: "ui_npc_u_barman".to_string(),
            bio: String::new(),
            classes: Vec::new(),
            community: String::new(),
            rank: 0,
            reputation: 0,
            visual: String::new(),
            supplies: String::new(),
            start_dialog: String::new(),
            actor_dialogs: Vec::new(),
            terrain_section: String::new(),
            sound_config: String::new(),
            npc_config: String::new(),
            money_min: 0,
            money_max: 0,
            money_infinite: false,
            no_random: false,
            default_for_community: false,
            mechanic_mode: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CharacterProfile {
    pub id: String,
    /// A fixed one, or else one chosen by class, rank and reputation.
    pub specific_character: String,
    pub character_class: String,
    pub rank: i32,
    pub reputation: i32,
}

impl Default for CharacterProfile {
    fn default() -> Self {
        CharacterProfile {
            id: String::new(),
            specific_character: String::new(),
            character_class: String::new(),
            rank: NO_RANK,
            reputation: NO_REPUTATION,
        }
    }
}

fn child_text(node: &XmlNode, name: &str, fallback: &str) -> String {
    node.child(name, 0)
        .map_or(fallback, |child| child.text.as_str())
        .to_string()
}

fn child_int(node: &XmlNode, name: &str, fallback: i32) -> i32 {
    node.child(name, 0)
        .filter(|child| !child.text.is_empty())
        .map_or(fallback, |child| strtol(&child.text).0)
}

fn attribute_int(node: &XmlNode, name: &str, fallback: i32) -> i32 {
    node.attribute(name).map_or(fallback, |a| strtol(a).0)
}

/// Returns the files [profiles] names under a line.
fn profile_files(system: &Ini, line: &str) -> Vec<String> {
    let mut files = Vec::new();
    if let Some(names) = system.read_string("profiles", line) {
        for i in 0..item_count(names, ',') {
            let item = get_item(names, i, ',');
            let name = trim(&item);
            if !name.is_empty() {
                files.push(name.to_string());
            }
        }
    }
    files
}

#[derive(Clone, Debug, Default)]
pub struct CharacterLibrary {
    characters: Vec<SpecificCharacter>,
    by_id: BTreeMap<String, usize>,
    profiles: BTreeMap<String, CharacterProfile>,
}

impl CharacterLibrary {
    /// Reads the files system.ltx's [profiles] names (`specific_characters_files`,
    /// `files`) from the configs folder's gameplay\. `read` reads a file there,
    /// relative to the configs folder.
    pub fn load(&mut self, system: &Ini, read: &dyn Fn(&str) -> Option<String>) -> bool {
        self.characters.clear();
        self.by_id.clear();
        self.profiles.clear();
        let xml_read = |path: &str| read(path.strip_prefix("configs/").unwrap_or(path));
        for file in profile_files(system, "specific_characters_files") {
            let mut xml = XmlReader::new();
            if !xml.load(&xml_read, "gameplay", &file, false) {
                continue;
            }
            let Some(root) = xml.root() else {
                continue;
            };
            for node in &root.children {
                if node.name != "specific_character" {
                    continue;
                }
                let mut c = SpecificCharacter {
                    id: node.attribute("id").unwrap_or("").to_string(),
                    ..SpecificCharacter::default()
                };
                if c.id.is_empty() || self.by_id.contains_key(&c.id) {
                    continue;
                }
                // `CSpecificCharacter::load_shared`.
                c.no_random = attribute_int(node, "no_random", 0) == 1;
                c.default_for_community = attribute_int(node, "team_default", 0) == 1;
                c.mechanic_mode = child_int(node, "mechanic_mode", 0) != 0;
                c.start_dialog = child_text(node, "start_dialog", "");
                for child in &node.children {
                    if child.name == "actor_dialog" {
                        c.actor_dialogs.push(child.text.clone());
                    }
                }
                c.icon = child_text(node, "icon", "ui_npc_u_barman");
                c.name = child_text(node, "name", "");
                c.bio = child_text(node, "bio", "");
                c.visual = child_text(node, "visual", "");
                c.supplies = child_text(node, "supplies", "").replace("\\n", "\n");
                c.npc_config = child_text(node, "npc_config", "");
                c.sound_config = child_text(node, "snd_config", "");
                c.terrain_section = child_text(node, "terrain_sect", "");
                // Sic: every class read is the first, as `CSpecificCharacter` reads "class" at
                // index 0.
                for _ in 0..node.child_count("class") {
                    c.classes.push(lower(&child_text(node, "class", "")));
                }
                c.community = lower(&child_text(node, "community", ""));
                c.rank = child_int(node, "rank", NO_RANK);
                c.reputation = child_int(node, "reputation", NO_REPUTATION);
                if let Some(money) = node.child("money", 0) {
                    c.money_min = attribute_int(money, "min", 0);
                    c.money_max = attribute_int(money, "max", 0).max(c.money_min);
                    c.money_infinite = attribute_int(money, "infinitive", 0) != 0;
                }
                self.by_id.insert(c.id.clone(), self.characters.len());
                self.characters.push(c);
            }
        }
        for file in profile_files(system, "files") {
            let mut xml = XmlReader::new();
            if !xml.load(&xml_read, "gameplay", &file, false) {
                continue;
            }
            let Some(root) = xml.root() else {
                continue;
            };
            for node in &root.children {
                if node.name != "character" {
                    continue;
                }
                let mut p = CharacterProfile {
                    id: node.attribute("id").unwrap_or("").to_string(),
                    ..CharacterProfile::default()
                };
                if p.id.is_empty() {
                    continue;
                }
                // `CCharacterInfo::load_shared`.
                p.specific_character = child_text(node, "specific_character", "");
                if p.specific_character.is_empty() {
                    p.character_class = lower(&child_text(node, "class", ""));
                    p.rank = child_int(node, "rank", NO_RANK);
                    p.reputation = child_int(node, "reputation", NO_REPUTATION);
                }
                self.profiles.insert(p.id.clone(), p);
            }
        }
        !self.characters.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&SpecificCharacter> {
        self.by_id.get(id).map(|&index| &self.characters[index])
    }

    pub fn profile(&self, id: &str) -> Option<&CharacterProfile> {
        self.profiles.get(id)
    }

    pub fn count(&self) -> usize {
        self.characters.len()
    }

    /// `CSE_ALifeTraderAbstract::specific_character`: picks a profile's own
    /// character, or else one of the characters of its class near its rank and
    /// reputation that isn't taken yet (taken: already given to someone), or else
    /// one of its class's community defaults. `random(n)` gives 0..n-1.
    pub fn pick(
        &self,
        profile_id: &str,
        taken: Option<&dyn Fn(&str) -> bool>,
        random: Option<&dyn Fn(i32) -> i32>,
    ) -> String {
        let Some(profile) = self.profile(profile_id) else {
            return if self.find(profile_id).is_some() {
                profile_id.to_string()
            } else {
                String::new()
            };
        };
        if !profile.specific_character.is_empty() {
            return profile.specific_character.clone();
        }
        let mut checked: Vec<&SpecificCharacter> = Vec::new();
        let mut defaults: Vec<&SpecificCharacter> = Vec::new();
        for c in &self.characters {
            if c.no_random {
                continue;
            }
            let class_found = c.classes.contains(&profile.character_class);
            if !profile.character_class.is_empty() && !class_found {
                continue;
            }
            if c.default_for_community {
                defaults.push(c);
            }
            if profile.rank != NO_RANK
                && c.rank.wrapping_sub(profile.rank).wrapping_abs() >= RANK_DELTA
            {
                continue;
            }
            if profile.reputation != NO_REPUTATION
                && c.reputation.wrapping_sub(profile.reputation).wrapping_abs() >= REPUTATION_DELTA
            {
                continue;
            }
            if !taken.is_some_and(|taken| taken(&c.id)) {
                checked.push(c);
            }
        }
        let from = if checked.is_empty() {
            &defaults
        } else {
            &checked
        };
        if from.is_empty() {
            return String::new();
        }
        let pick = random.map_or(0, |random| random(from.len() as i32));
        from[pick.max(0).min(from.len() as i32 - 1) as usize]
            .id
            .clone()
    }
}

/// `CHARACTER_COMMUNITY` and the community relations (game_relations.ltx).
#[derive(Clone, Debug, Default)]
pub struct Communities {
    /// Name and index.
    list: Vec<(String, i32)>,
    relations: BTreeMap<(i32, i32), i32>,
}

impl Communities {
    pub fn load(&mut self, system: &Ini) -> bool {
        self.list.clear();
        self.relations.clear();
        let Some(text) = system.read_string("game_relations", "communities") else {
            return false;
        };
        let n = item_count(text, ',');
        let mut i = 0;
        while i + 1 < n {
            self.list.push((
                lower(trim(&get_item(text, i, ','))),
                strtol(&get_item(text, i + 1, ',')).0,
            ));
            i += 2;
        }
        // [communities_relations]: a line per community, with a value per community in
        // the list's order.
        for (name, index) in &self.list {
            if let Some(row) = system.read_string("communities_relations", name) {
                for j in 0..item_count(row, ',').min(self.list.len() as u32) {
                    self.relations.insert(
                        (*index, self.list[j as usize].1),
                        strtol(&get_item(row, j, ',')).0,
                    );
                }
            }
        }
        true
    }

    /// Returns the community's index (its number in [game_relations] communities),
    /// or -1 if there is none.
    pub fn index(&self, name: &str) -> i32 {
        let n = lower(name);
        self.list
            .iter()
            .find(|(community, _)| *community == n)
            .map_or(-1, |(_, index)| *index)
    }

    /// Returns the community of an index, or "" if there is none.
    pub fn name(&self, index: i32) -> &str {
        self.list
            .iter()
            .find(|(_, i)| *i == index)
            .map_or("", |(community, _)| community.as_str())
    }

    /// [communities_relations]: returns how a community stands toward another.
    pub fn relation(&self, from: i32, to: i32) -> i32 {
        self.relations.get(&(from, to)).copied().unwrap_or(0)
    }

    pub fn set_relation(&mut self, from: i32, to: i32, goodwill: i32) {
        self.relations.insert((from, to), goodwill);
    }

    /// Returns all community-to-community relation entries, for saving.
    pub fn relations_entries(&self) -> Vec<((i32, i32), i32)> {
        self.relations.iter().map(|(k, v)| (*k, *v)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    /// The C++ `TestCharacters`.
    #[test]
    fn characters() {
        let files: BTreeMap<&str, &str> = [
            (
                "gameplay/chars.xml",
                concat!(
                    "<xml>",
                    "<specific_character id=\"novice_a\"><class>sim_novice</class><rank>10</rank><reputation>0</reputation>",
                    "<community>Stalker</community><visual>actors\\a</visual><name>st_a</name><money min=\"50\" max=\"20\"/></specific_character>",
                    "<specific_character id=\"novice_b\"><class>sim_novice</class><rank>12</rank><community>stalker</community><visual>actors\\b</visual></specific_character>",
                    "<specific_character id=\"veteran\"><class>sim_novice</class><rank>90</rank><community>stalker</community></specific_character>",
                    "<specific_character id=\"fallback\" team_default=\"1\"><class>sim_novice</class><rank>500</rank></specific_character>",
                    "<specific_character id=\"story\" no_random=\"1\"><class>sim_novice</class><rank>11</rank></specific_character>",
                    "</xml>"
                ),
            ),
            (
                "gameplay/profiles.xml",
                "<xml><character id=\"novice\"><class>sim_novice</class><rank>11</rank></character><character id=\"named\"><specific_character>veteran</specific_character></character></xml>",
            ),
        ]
        .into_iter()
        .collect();
        let system = Ini::parse(
            "[profiles]\nspecific_characters_files = chars\nfiles = profiles\n[game_relations]\ncommunities = stalker, 0, bandit, 1\n[communities_relations]\nstalker = 0, -1000\nbandit = -1000, 50\n",
            "",
            &NoFiles,
        );

        let mut library = CharacterLibrary::default();
        assert!(
            library.load(&system, &|path| files
                .get(path)
                .map(|text| text.to_string()))
                && library.count() == 5,
            "the specific characters load"
        );
        let a = library.find("novice_a").expect("a character");
        assert!(
            a.community == "stalker" && a.visual == "actors\\a" && a.name == "st_a" && a.rank == 10,
            "a character's fields"
        );
        assert!(
            a.money_min == 50 && a.money_max == 50,
            "money's max is at least its min"
        );
        let first = |_: i32| 0;
        assert_eq!(
            library.pick("novice", Some(&|_| false), Some(&first)),
            "novice_a",
            "a profile picks a character of its class near its rank"
        );
        assert_eq!(
            library.pick("novice", Some(&|id| id == "novice_a"), Some(&first)),
            "novice_b",
            "one that isn't taken"
        );
        assert_eq!(
            library.pick("novice", Some(&|id| id != "fallback"), Some(&first)),
            "fallback",
            "all taken, a community default"
        );
        assert_eq!(
            library.pick("named", None, Some(&first)),
            "veteran",
            "a profile's own character"
        );
        assert!(
            library.pick("novice_b", None, None) == "novice_b"
                && library.pick("nobody", None, None).is_empty(),
            "a character id, and none"
        );

        let mut communities = Communities::default();
        assert!(
            communities.load(&system)
                && communities.index("Bandit") == 1
                && communities.name(0) == "stalker"
                && communities.index("x") == -1
                && communities.name(9).is_empty()
        );
        assert!(
            communities.relation(0, 1) == -1000
                && communities.relation(1, 1) == 50
                && communities.relation(1, 7) == 0
        );
        communities.set_relation(0, 1, 250);
        assert_eq!(communities.relation(0, 1), 250);
    }
}
