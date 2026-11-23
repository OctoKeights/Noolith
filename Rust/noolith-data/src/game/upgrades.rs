//! Item upgrades. The port of `Converter/NoolithData/src/Game/Upgrades.cpp`
//! (OpenXRay xrGame: `inventory::upgrade::Manager` with its `Root`, `Group` and
//! `Upgrade`, and `CInventoryItem`'s upgrade list).
//!
//! It has the tree of upgrades an item's section names, which of them can be
//! installed on an item given what it already has, and what the installed ones
//! add to its settings. The scripts' functors (the precondition, the effect,
//! the text of what's needed) go through the host.

use crate::ini::{Ini, get_item, item_count};
use crate::text::{atof, strtol};
use std::collections::BTreeMap;
use std::rc::Rc;

/// `UpgradeStateResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeResult {
    Ok,
    /// `result_e_unknown`: the player hasn't learned of it.
    Unknown,
    /// `result_e_installed`.
    Installed,
    /// `result_e_parents`: what it builds on isn't installed.
    Parents,
    /// `result_e_group`: another of its group is installed.
    Group,
    /// `result_e_precondition_money`.
    PreconditionMoney,
    /// `result_e_precondition_quest`.
    PreconditionQuest,
    /// `result_e_cant_do`.
    CantDo,
    /// Not an upgrade of this item.
    NoSuch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upgrade {
    /// Its section.
    pub id: String,
    /// The group it's an element of.
    pub group: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// The settings it adds.
    pub section: String,
    pub precondition_functor: String,
    pub precondition_parameter: String,
    pub effect_functor: String,
    pub effect_parameter: String,
    pub prereq_functor: String,
    pub prereq_parameter: String,
    /// The groups it opens.
    pub effects: Vec<String>,
    /// What it improves, for its tooltip.
    pub properties: Vec<String>,
    // Its cell in the upgrade window's scheme.
    pub scheme_x: i32,
    pub scheme_y: i32,
    pub known: bool,
}

/// `precondition_functor(parameter, section)`: 0 for ok, 1 for can't do (no
/// money), and 2 when the quest isn't done.
pub type UpgradePrecondition = dyn Fn(&str, &str, &str) -> i32;
/// `effect_functor(parameter, section, loading)`.
pub type UpgradeEffect = dyn Fn(&str, &str, &str, bool);
/// `prereq_functor(params, section)`: the text of what the upgrade needs.
pub type UpgradePrerequisites = dyn Fn(&str, &str, &str) -> String;

/// The scripts' functors, each called with the functor's name, its parameter
/// and the upgrade's settings section. Left empty, a precondition answers 0
/// (allowed), and the others do nothing.
#[derive(Default)]
pub struct UpgradeHost {
    pub precondition: Option<Box<UpgradePrecondition>>,
    pub effect: Option<Box<UpgradeEffect>>,
    pub prerequisites: Option<Box<UpgradePrerequisites>>,
}

#[derive(Default)]
struct Group {
    /// The upgrades in it.
    elements: Vec<String>,
    /// The upgrades (or roots) that open it.
    parents: Vec<String>,
}

#[derive(Default)]
struct Root {
    scheme: String,
    /// Every upgrade under it.
    upgrades: Vec<String>,
}

pub struct UpgradeManager {
    pub host: UpgradeHost,
    /// Clear Sky's rule: an upgrade needs the upgrade it builds on, not just one of
    /// that one's group.
    pub clear_sky_rules: bool,
    system: Rc<Ini>,
    roots: BTreeMap<String, Root>,
    groups: BTreeMap<String, Group>,
    upgrades: BTreeMap<String, Upgrade>,
}

fn upgrade_line(ini: &Ini, section: &str, line: &str) -> String {
    ini.read_string(section, line).unwrap_or("").to_string()
}

fn upgrade_list(text: &str) -> Vec<String> {
    (0..item_count(text, ','))
        .map(|i| get_item(text, i, ','))
        .filter(|item| !item.is_empty())
        .collect()
}

fn contains(list: &[String], value: &str) -> bool {
    list.iter().any(|item| item == value)
}

impl UpgradeManager {
    pub fn new(system_ini: Rc<Ini>) -> UpgradeManager {
        UpgradeManager {
            host: UpgradeHost::default(),
            clear_sky_rules: false,
            system: system_ini,
            roots: BTreeMap::new(),
            groups: BTreeMap::new(),
            upgrades: BTreeMap::new(),
        }
    }

    /// `Root::construct`: the item's "upgrades" groups and its scheme, read the
    /// first time the item is asked about. Returns false if the item can't be
    /// upgraded.
    fn root_of(&mut self, item_section: &str) -> bool {
        if self.roots.contains_key(item_section) {
            return true;
        }
        if !self.system.section_exist(item_section) {
            return false;
        }
        let list = upgrade_line(&self.system, item_section, "upgrades");
        if list.is_empty() {
            return false;
        }
        let mut root = Root {
            scheme: upgrade_line(&self.system, item_section, "upgrade_scheme"),
            upgrades: Vec::new(),
        };
        for group in upgrade_list(&list) {
            self.add_group(&group, item_section, &mut root);
        }
        self.roots.insert(item_section.to_string(), root);
        true
    }

    fn add_group(&mut self, group_id: &str, parent: &str, root: &mut Root) {
        // `Manager::add_group`: a group met again only gains the new parent.
        let is_new = !self.groups.contains_key(group_id);
        let elements = if is_new {
            upgrade_list(&upgrade_line(&self.system, group_id, "elements"))
        } else {
            Vec::new()
        };
        let group = self.groups.entry(group_id.to_string()).or_default();
        if !contains(&group.parents, parent) {
            group.parents.push(parent.to_string());
        }
        if is_new {
            group.elements = elements;
        }
        for element in group.elements.clone() {
            self.add_upgrade(&element, group_id, root);
        }
    }

    fn add_upgrade(&mut self, upgrade_id: &str, group_id: &str, root: &mut Root) {
        if !contains(&root.upgrades, upgrade_id) {
            root.upgrades.push(upgrade_id.to_string());
        }
        if self.upgrades.contains_key(upgrade_id) {
            return;
        }
        if !self.system.section_exist(upgrade_id) {
            return;
        }
        // `Upgrade::construct`.
        let system = Rc::clone(&self.system);
        let line = |name: &str| upgrade_line(&system, upgrade_id, name);
        let known = line("known");
        let index = line("scheme_index");
        let cell = item_count(&index, ',') >= 2;
        let u = Upgrade {
            id: upgrade_id.to_string(),
            group: group_id.to_string(),
            name: line("name"),
            description: line("description"),
            icon: line("icon"),
            section: line("section"),
            precondition_functor: line("precondition_functor"),
            precondition_parameter: line("precondition_parameter"),
            effect_functor: line("effect_functor"),
            effect_parameter: line("effect_parameter"),
            prereq_functor: line("prereq_functor"),
            prereq_parameter: line("prereq_params"),
            effects: upgrade_list(&line("effects")),
            properties: upgrade_list(&line("property")),
            scheme_x: if cell {
                strtol(&get_item(&index, 0, ',')).0
            } else {
                -1
            },
            scheme_y: if cell {
                strtol(&get_item(&index, 1, ',')).0
            } else {
                -1
            },
            known: !known.is_empty() && Ini::is_bool(&known),
        };
        let opened = u.effects.clone();
        self.upgrades.insert(upgrade_id.to_string(), u);
        for group in opened {
            self.add_group(&group, upgrade_id, root);
        }
    }

    /// Returns the item's upgrade scheme (the window's layout), or empty if the
    /// item can't be upgraded.
    pub fn scheme(&mut self, item_section: &str) -> String {
        if !self.root_of(item_section) {
            return String::new();
        }
        self.roots[item_section].scheme.clone()
    }

    /// Returns every upgrade in the item's tree.
    pub fn upgrades_of(&mut self, item_section: &str) -> Vec<&Upgrade> {
        if !self.root_of(item_section) {
            return Vec::new();
        }
        self.roots[item_section]
            .upgrades
            .iter()
            .filter_map(|id| self.upgrades.get(id))
            .collect()
    }

    pub fn find(&self, upgrade_id: &str) -> Option<&Upgrade> {
        self.upgrades.get(upgrade_id)
    }

    pub fn by_index(&mut self, item_section: &str, x: i32, y: i32) -> Option<&Upgrade> {
        self.upgrades_of(item_section)
            .into_iter()
            .find(|u| u.scheme_x == x && u.scheme_y == y)
    }

    /// `CInventoryItem::has_upgrade_group`.
    fn has_group(&self, installed: &[String], group_id: &str) -> bool {
        installed
            .iter()
            .any(|id| self.find(id).is_some_and(|u| u.group == group_id))
    }

    /// `Upgrade::can_install` on an item with those upgrades installed.
    pub fn can_install(
        &mut self,
        item_section: &str,
        installed: &[String],
        upgrade_id: &str,
        loading: bool,
    ) -> UpgradeResult {
        if !self.root_of(item_section) {
            return UpgradeResult::NoSuch;
        }
        let Some(upgrade) = self
            .find(upgrade_id)
            .filter(|_| contains(&self.roots[item_section].upgrades, upgrade_id))
        else {
            return UpgradeResult::NoSuch;
        };
        if loading {
            return UpgradeResult::Ok;
        }
        // `UpgradeBase::can_install`.
        if !upgrade.known {
            return UpgradeResult::Unknown;
        }
        if contains(installed, upgrade_id) {
            return UpgradeResult::Installed;
        }
        // `Group::can_install`: what the group builds on, then the others of the group.
        let mut result = UpgradeResult::Ok;
        if let Some(group) = self.groups.get(&upgrade.group) {
            for parent in &group.parents {
                // What isn't an upgrade is the root.
                let Some(p) = self.find(parent) else { continue };
                let missing = if self.clear_sky_rules {
                    !contains(installed, parent)
                } else {
                    !self.has_group(installed, &p.group)
                };
                if missing {
                    result = UpgradeResult::Parents;
                    break;
                }
            }
            if result == UpgradeResult::Ok
                && group
                    .elements
                    .iter()
                    .any(|other| other != upgrade_id && contains(installed, other))
            {
                result = UpgradeResult::Group;
            }
        }
        // `Upgrade::can_install`: the scripts' precondition.
        let script = match &self.host.precondition {
            Some(precondition) if !upgrade.precondition_functor.is_empty() => precondition(
                &upgrade.precondition_functor,
                &upgrade.precondition_parameter,
                &upgrade.section,
            ),
            _ => 0,
        };
        match script {
            0 => result,
            1 if self.clear_sky_rules => {
                if result != UpgradeResult::Ok {
                    result
                } else {
                    UpgradeResult::PreconditionMoney
                }
            }
            1 => UpgradeResult::CantDo,
            2 => {
                if result != UpgradeResult::Ok {
                    result
                } else {
                    UpgradeResult::PreconditionQuest
                }
            }
            _ => UpgradeResult::Ok,
        }
    }

    /// `Manager::upgrade_install`: on success, the upgrade joins the list and its
    /// effect functor runs.
    pub fn install(
        &mut self,
        item_section: &str,
        installed: &mut Vec<String>,
        upgrade_id: &str,
        loading: bool,
    ) -> bool {
        if self.can_install(item_section, installed, upgrade_id, loading) != UpgradeResult::Ok {
            return false;
        }
        // X-Ray stops on an upgrade whose settings section is missing or empty.
        let Some(upgrade) = self
            .find(upgrade_id)
            .filter(|u| !u.section.is_empty() && self.system.section_exist(&u.section))
        else {
            return false;
        };
        if let Some(effect) = self
            .host
            .effect
            .as_ref()
            .filter(|_| !upgrade.effect_functor.is_empty())
        {
            effect(
                &upgrade.effect_functor,
                &upgrade.effect_parameter,
                &upgrade.section,
                loading,
            );
        }
        if !contains(installed, upgrade_id) {
            installed.push(upgrade_id.to_string());
        }
        true
    }

    /// `Manager::init_install`: the section's `installed_upgrades`, as a new item
    /// comes with them.
    pub fn init_install(&mut self, item_section: &str, installed: &mut Vec<String>) {
        if !self.root_of(item_section) {
            return;
        }
        for id in upgrade_list(&upgrade_line(
            &self.system,
            item_section,
            "installed_upgrades",
        )) {
            self.install(item_section, installed, &id, true);
        }
    }

    /// `Manager::make_known_upgrade`.
    pub fn make_known(&mut self, upgrade_id: &str) -> bool {
        match self.upgrades.get_mut(upgrade_id) {
            Some(upgrade) => {
                upgrade.known = true;
                true
            }
            None => false,
        }
    }

    /// `Manager::is_known_upgrade`.
    pub fn is_known(&self, upgrade_id: &str) -> bool {
        self.find(upgrade_id).is_some_and(|u| u.known)
    }

    pub fn prerequisites(&self, upgrade_id: &str) -> String {
        match (self.find(upgrade_id), &self.host.prerequisites) {
            (Some(u), Some(prerequisites)) if !u.prereq_functor.is_empty() => {
                prerequisites(&u.prereq_functor, &u.prereq_parameter, &u.section)
            }
            _ => String::new(),
        }
    }

    /// Returns a number of the item's settings with its upgrades: the item
    /// section's own value, and what each installed upgrade's section adds
    /// (`CInventoryItem::process_if_exists` adds numbers).
    pub fn value(
        &self,
        item_section: &str,
        installed: &[String],
        line: &str,
        fallback: f32,
    ) -> f32 {
        let mut value = match self.system.read_string(item_section, line) {
            Some(base) if !base.is_empty() => atof(base) as f32,
            _ => fallback,
        };
        for u in installed.iter().filter_map(|id| self.find(id)) {
            if let Some(add) = self
                .system
                .read_string(&u.section, line)
                .filter(|add| !add.is_empty())
            {
                value += atof(add) as f32;
            }
        }
        value
    }

    /// Returns a setting the upgrades replace (`process_if_exists_set`: flags and
    /// names). The last installed one that has it wins.
    pub fn text(
        &self,
        item_section: &str,
        installed: &[String],
        line: &str,
        fallback: &str,
    ) -> String {
        let mut value = self
            .system
            .read_string(item_section, line)
            .unwrap_or(fallback);
        for u in installed.iter().filter_map(|id| self.find(id)) {
            if let Some(set) = self
                .system
                .read_string(&u.section, line)
                .filter(|set| !set.is_empty())
            {
                value = set;
            }
        }
        value.to_string()
    }

    /// Returns a copy of `base` with all numeric and string overrides from
    /// `installed` upgrades applied (`inv_weight`, `cost`, `ammo_mag_size`,
    /// `additional_inventory_weight2`, `artefact_count`, `fire_modes`, and
    /// outfit/helmet protection & restore properties).
    pub fn apply_to_info(
        &mut self,
        base: &crate::game::items::ItemInfo,
        installed: &[String],
    ) -> crate::game::items::ItemInfo {
        let mut out = base.clone();
        if installed.is_empty() || !self.root_of(&base.section) {
            return out;
        }
        let s = &base.section;
        out.weight = self.value(s, installed, "inv_weight", base.weight).max(0.0);
        out.cost = self.value(s, installed, "cost", base.cost).max(0.0);
        if base.mag_size > 0 {
            out.mag_size = (self
                .value(s, installed, "ammo_mag_size", base.mag_size as f32)
                .round() as i32)
                .max(1);
        }
        out.fire_modes = self.text(s, installed, "fire_modes", &base.fire_modes);
        let add_w_key = if self.system.line_exist(s, "additional_inventory_weight2") {
            "additional_inventory_weight2"
        } else {
            "additional_inventory_weight"
        };
        out.additional_weight = self.value(s, installed, add_w_key, base.additional_weight);
        out.artefact_count = (self
            .value(s, installed, "artefact_count", base.artefact_count as f32)
            .round() as i32)
            .clamp(0, 5);
        for prop in [
            "burn_protection",
            "shock_protection",
            "chemical_burn_protection",
            "radiation_protection",
            "telepatic_protection",
            "strike_protection",
            "explosion_protection",
            "wound_protection",
            "fire_wound_protection",
            "health_restore_speed",
            "radiation_restore_speed",
            "satiety_restore_speed",
            "power_restore_speed",
            "bleeding_restore_speed",
        ] {
            let v = self.value(s, installed, prop, base.property(prop));
            if v != 0.0 {
                out.properties.insert(prop.to_string(), v);
            } else {
                out.properties.remove(prop);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;
    use std::cell::{Cell, RefCell};

    /// The C++ tests' `TestUpgrades`.
    #[test]
    fn upgrades() {
        // A rifle with two rows, a -> (c or d) and b on its own, as the games lay them
        // out.
        let system = Rc::new(Ini::parse(
            "[wpn]\nupgrades = gr_a, gr_b\nupgrade_scheme = scheme_1\ninstalled_upgrades = up_b\ncam_dispersion = 0.5\ninv_weight = 3\nscope_status = 0\n\
             [gr_a]\nelements = up_a\n[gr_cd]\nelements = up_c, up_d\n[gr_b]\nelements = up_b\n\
             [up_a]\nscheme_index = 0, 0\nknown = 1\neffects = gr_cd\nsection = sect_a\nproperty = prop_recoil\nprecondition_functor = f.pre\nprecondition_parameter = a\n\
             effect_functor = f.eff\neffect_parameter = x\nprereq_functor = f.req\nprereq_params = \nname = st_a\ndescription = st_a_d\nicon = ui_a\n\
             [up_c]\nscheme_index = 1, 0\nknown = 1\nsection = sect_c\nprecondition_functor = f.pre\nprecondition_parameter = c\n\
             [up_d]\nscheme_index = 1, 1\nsection = sect_d\n\
             [up_b]\nscheme_index = 0, 1\nknown = 1\nsection = sect_b\n\
             [sect_a]\ncost = 550\ncam_dispersion = -0.16\n[sect_c]\ncam_dispersion = -0.1\ninv_weight = -0.5\n[sect_d]\ncost = 1\n[sect_b]\nscope_status = 1\n[plain]\ncost = 1\n",
            "",
            &NoFiles,
        ));
        let mut manager = UpgradeManager::new(system);
        let money = Rc::new(Cell::new(0));
        let effects: Rc<RefCell<Vec<String>>> = Rc::default();
        let purse = Rc::clone(&money);
        manager.host.precondition = Some(Box::new(move |_, parameter, _| {
            if parameter == "c" && purse.get() < 100 {
                1
            } else {
                0
            }
        }));
        let done = Rc::clone(&effects);
        manager.host.effect = Some(Box::new(move |functor, _, section, loading| {
            done.borrow_mut().push(format!(
                "{functor}:{section}{}",
                if loading { ":loading" } else { "" }
            ))
        }));
        manager.host.prerequisites = Some(Box::new(|functor, parameter, section| {
            format!("{functor}({parameter}) for {section}")
        }));

        // An item's tree, its scheme and the cells.
        assert!(
            manager.scheme("wpn") == "scheme_1"
                && manager.scheme("plain").is_empty()
                && manager.scheme("nowhere").is_empty()
        );
        assert_eq!(
            manager
                .upgrades_of("wpn")
                .iter()
                .map(|u| u.id.as_str())
                .collect::<Vec<_>>(),
            ["up_a", "up_c", "up_d", "up_b"]
        );
        assert!(
            manager
                .by_index("wpn", 1, 1)
                .is_some_and(|u| u.id == "up_d")
                && manager.by_index("wpn", 5, 5).is_none()
        );
        assert!(
            manager.find("up_a").unwrap().properties == ["prop_recoil"]
                && manager.find("up_a").unwrap().group == "gr_a"
                && manager.find("up_c").unwrap().group == "gr_cd"
        );
        assert!(
            manager.prerequisites("up_a") == "f.req() for sect_a"
                && manager.prerequisites("up_b").is_empty()
        );

        // An item comes with its installed upgrades.
        let mut installed = Vec::new();
        manager.init_install("wpn", &mut installed);
        assert!(
            installed == ["up_b"]
                && effects.borrow().is_empty()
                && manager.text("wpn", &installed, "scope_status", "") == "1"
        );
        // Not before what it builds on, not unknown ones, and not twice.
        money.set(1000);
        assert_eq!(
            manager.can_install("wpn", &installed, "up_c", false),
            UpgradeResult::Parents
        );
        money.set(0);
        assert_eq!(
            manager.can_install("wpn", &installed, "up_d", false),
            UpgradeResult::Unknown
        );
        assert_eq!(
            manager.can_install("wpn", &installed, "up_b", false),
            UpgradeResult::Installed
        );
        assert_eq!(
            manager.can_install("plain", &installed, "up_a", false),
            UpgradeResult::NoSuch
        );
        // An installed upgrade adds its numbers to the item's.
        assert!(manager.install("wpn", &mut installed, "up_a", false) && installed.len() == 2);
        assert!(
            (manager.value("wpn", &installed, "cam_dispersion", 0.0) - 0.34).abs() < 1e-5
                && effects.borrow().last().unwrap() == "f.eff:sect_a"
        );
        // The scripts' precondition can refuse (no money).
        assert_eq!(
            manager.can_install("wpn", &installed, "up_c", false),
            UpgradeResult::CantDo
        );
        manager.clear_sky_rules = true;
        assert_eq!(
            manager.can_install("wpn", &installed, "up_c", false),
            UpgradeResult::PreconditionMoney
        );
        manager.clear_sky_rules = false;
        // One of a group shuts out the others.
        money.set(1000);
        assert!(
            manager.make_known("up_d")
                && manager.is_known("up_d")
                && !manager.make_known("nothing")
                && manager.install("wpn", &mut installed, "up_c", false)
        );
        assert_eq!(
            manager.can_install("wpn", &installed, "up_d", false),
            UpgradeResult::Group
        );
        assert!(
            (manager.value("wpn", &installed, "inv_weight", 0.0) - 2.5).abs() < 1e-5
                && manager.value("wpn", &installed, "nothing", 7.0) == 7.0
        );
    }
}
