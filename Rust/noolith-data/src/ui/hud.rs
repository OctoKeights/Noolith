//! The game's HUD from maingame.xml. The port of
//! `Converter/NoolithData/src/Ui/UiHud.cpp` (OpenXRay xrGame/ui/UIMainIngameWnd
//! and UIHudStatesWnd).
//!
//! It has the health and stamina bars, the active weapon's ammo, the warning
//! indicators (hunger, radiation, bleeding, overweight, a worn outfit, helmet
//! or weapon), the boosters working, and the four quick slots with their
//! counts.
//!
//! The actor the HUD shows is the game's, shared as an [`ActorRef`] where the
//! C++ keeps a pointer to it.

use crate::cpp::{clamp_f32, f32_to_u32, max_f32, min_f32};
use crate::game::actor::{Actor, ActorRef, ItemRef};
use crate::game::items::{HELMET_SLOT, INV_SLOT_2, INV_SLOT_3, ItemInfo, ItemKind, OUTFIT_SLOT};
use crate::ini::get_item;
use crate::text::{atof, strtol};
use crate::ui::controls::*;
use crate::ui::core::{
    BASE_HEIGHT, BASE_WIDTH, Color, DrawQuad, Rect, WHITE, color_argb, has_ui, with_ui,
};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init::{self, XmlScope};
use crate::window_type;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `INV_GRID_WIDTH`: the equipment icons' cell, in texels.
const ICON_CELL: f32 = 50.0;

fn icon_rect(info: &ItemInfo) -> Rect {
    Rect::new(
        info.grid_x as f32 * ICON_CELL,
        info.grid_y as f32 * ICON_CELL,
        info.grid_x.wrapping_add(info.grid_width) as f32 * ICON_CELL,
        info.grid_y.wrapping_add(info.grid_height) as f32 * ICON_CELL,
    )
}

type Part = RefCell<Option<Wnd>>;

/// `CUIMainIngameWnd`'s data.
pub struct HudData {
    pickup_icon: Part,
    pickup_rect: Cell<Rect>,
    quick_info: Part,
    use_tip: RefCell<String>,
    actor: RefCell<Option<ActorRef>>,
    // [hud_cursor].
    crosshair_loaded: Cell<bool>,
    cross_length: Cell<f32>,
    min_radius: Cell<f32>,
    max_radius: Cell<f32>,
    cross_color: Cell<Color>,
    // `hud_states`.
    health: Part,
    stamina: Part,
    cur_ammo: Part,
    fmj_ammo: Part,
    ap_ammo: Part,
    grenade: Part,
    weapon_icon: Part,
    fire_mode: Part,
    // The warning circles.
    starvation: Part,
    helmet_broken: Part,
    outfit_broken: Part,
    weapon_broken: Part,
    overweight: Part,
    radiation: Part,
    bleeding: Part,
    boosters: [Part; 8],
    quick_icons: [Part; 4],
    quick_counters: [Part; 4],
    quick_texts: [Part; 4],
}

impl Default for HudData {
    fn default() -> HudData {
        HudData {
            pickup_icon: Part::default(),
            pickup_rect: Cell::new(Rect::default()),
            quick_info: Part::default(),
            use_tip: RefCell::new(String::new()),
            actor: RefCell::new(None),
            crosshair_loaded: Cell::new(false),
            cross_length: Cell::new(0.015),
            min_radius: Cell::new(0.0),
            max_radius: Cell::new(1.0),
            cross_color: Cell::new(0x80B3_B3B3),
            health: Part::default(),
            stamina: Part::default(),
            cur_ammo: Part::default(),
            fmj_ammo: Part::default(),
            ap_ammo: Part::default(),
            grenade: Part::default(),
            weapon_icon: Part::default(),
            fire_mode: Part::default(),
            starvation: Part::default(),
            helmet_broken: Part::default(),
            outfit_broken: Part::default(),
            weapon_broken: Part::default(),
            overweight: Part::default(),
            radiation: Part::default(),
            bleeding: Part::default(),
            boosters: Default::default(),
            quick_icons: Default::default(),
            quick_counters: Default::default(),
            quick_texts: Default::default(),
        }
    }
}

fn get(part: &Part) -> Option<Wnd> {
    part.borrow().clone()
}

/// Sets an indicator's level: 0 hidden, 1 green, 2 yellow and 3 red.
fn set_level(indicator: &Part, base: &str, level: i32) {
    let Some(indicator) = get(indicator) else {
        return;
    };
    if level <= 0 {
        indicator.show(false);
        return;
    }
    const COLOURS: [&str; 4] = ["", "_green", "_yellow", "_red"];
    indicator.init_texture(&format!("{}{}", base, COLOURS[level.min(3) as usize]));
    indicator.set_stretch_texture(true);
    indicator.show(true);
}

fn update_indicators(d: &HudData, actor: &ActorRef) {
    let actor = actor.borrow();
    let c = &actor.condition;
    // `CUIMainIngameWnd::UpdateMainIndicators`.
    let level3 = |v: f32| {
        if v <= 0.0001 {
            0
        } else if v < 0.35 {
            1
        } else if v < 0.7 {
            2
        } else {
            3
        }
    };
    set_level(
        &d.bleeding,
        "ui_inGame2_circle_bloodloose",
        level3(c.bleeding),
    );
    set_level(
        &d.radiation,
        "ui_inGame2_circle_radiation",
        level3(c.radiation),
    );
    let satiety_k = (c.satiety - c.satiety_critical)
        / if c.satiety >= c.satiety_critical {
            1.0 - c.satiety_critical
        } else {
            c.satiety_critical
        };
    set_level(
        &d.starvation,
        "ui_inGame2_circle_hunger",
        if satiety_k > 0.5 {
            0
        } else if satiety_k > 0.0 {
            1
        } else if satiety_k > -0.5 {
            2
        } else {
            3
        },
    );
    let worn = |item: Option<ItemRef>| {
        let Some(item) = item else { return 0 };
        let cond = item.borrow().condition;
        if cond >= 0.75 {
            0
        } else if cond > 0.5 {
            1
        } else if cond > 0.25 {
            2
        } else {
            3
        }
    };
    set_level(
        &d.outfit_broken,
        "ui_inGame2_circle_Armorbroken",
        worn(actor.inventory.item_from_slot(OUTFIT_SLOT)),
    );
    set_level(
        &d.helmet_broken,
        "ui_inGame2_circle_Helmetbroken",
        worn(actor.inventory.item_from_slot(HELMET_SLOT)),
    );
    let weapon = if actor.active_slot == INV_SLOT_2 || actor.active_slot == INV_SLOT_3 {
        actor.active_item()
    } else {
        None
    };
    set_level(
        &d.weapon_broken,
        "ui_inGame2_circle_Gunbroken",
        worn(weapon),
    );
    let (weight, max_weight) = (actor.inventory.total_weight(), actor.max_carry_weight());
    set_level(
        &d.overweight,
        "ui_inGame2_circle_Overweight",
        if weight >= max_weight - 10.0 {
            if weight > max_weight { 3 } else { 2 }
        } else {
            0
        },
    );
}

fn update_boosters(d: &HudData, actor: &ActorRef) {
    // `CUIMainIngameWnd::UpdateBoosterIndicators`, in the order of maingame.xml.
    const TYPES: [&str; 8] = [
        "telepat_protection",
        "radiation_protection",
        "chemburn_protection",
        "bleeding_restore",
        "max_weight",
        "health_restore",
        "power_restore",
        "radiation_restore",
    ];
    let actor = actor.borrow();
    for (booster, kind) in d.boosters.iter().zip(TYPES) {
        if let Some(booster) = get(booster) {
            booster.show(actor.condition.boost_value(kind) != 0.0);
        }
    }
}

fn update_active_item(d: &HudData, actor: &ActorRef) {
    // `CUIHudStatesWnd::UpdateActiveItemInfo` with `CWeapon::GetBriefInfo`.
    let actor = actor.borrow();
    let item = actor.active_item();
    let info = item.as_ref().and_then(|item| item.borrow().info.clone());
    let weapon = info
        .as_ref()
        .is_some_and(|info| info.kind == ItemKind::Weapon && !info.ammo_classes.is_empty());
    let grenades = info
        .as_ref()
        .is_some_and(|info| info.kind == ItemKind::Grenade);
    for (s, is_ap) in [
        (&d.cur_ammo, false),
        (&d.fmj_ammo, false),
        (&d.ap_ammo, true),
        (&d.weapon_icon, false),
    ] {
        if let Some(s) = get(s) {
            s.show(weapon || (grenades && !is_ap));
        }
    }
    if let Some(fire_mode) = get(&d.fire_mode) {
        fire_mode.show(weapon);
    }
    if let Some(grenade) = get(&d.grenade) {
        grenade.show(false);
    }
    let (Some(item), Some(info)) = (item, info) else {
        return;
    };
    if grenades {
        show_grenades(d, &actor, &item, &info);
    } else if weapon {
        show_weapon(d, &actor, &item, &info);
    }
}

/// Shows an item's icon from ui\ui_icon_equipment.
fn set_equipment_icon(icon: &Wnd, info: &ItemInfo) {
    icon.init_texture("ui\\ui_icon_equipment");
    icon.set_texture_rect(icon_rect(info));
    icon.set_stretch_texture(true);
}

/// Grenades in hand: how many of the kind the actor has, and its icon.
fn show_grenades(d: &HudData, actor: &Actor, item: &ItemRef, info: &ItemInfo) {
    let section = item.borrow().section.clone();
    let n = actor
        .inventory
        .all()
        .iter()
        .filter(|i| {
            let i = i.borrow();
            i.info
                .as_ref()
                .is_some_and(|info| info.kind == ItemKind::Grenade)
                && i.section == section
        })
        .count();
    if let Some(cur_ammo) = get(&d.cur_ammo) {
        cur_ammo.set_text(&n.to_string());
    }
    if let Some(fmj_ammo) = get(&d.fmj_ammo) {
        fmj_ammo.set_text("");
    }
    if let Some(weapon_icon) = get(&d.weapon_icon) {
        set_equipment_icon(&weapon_icon, info);
    }
}

/// A weapon in hand: the magazine, the ammo of its first two kinds, the fire
/// mode, and the icon of the ammo it's loaded with.
fn show_weapon(d: &HudData, actor: &Actor, item: &ItemRef, info: &ItemInfo) {
    if let Some(cur_ammo) = get(&d.cur_ammo) {
        cur_ammo.set_text(&item.borrow().ammo.to_string());
    }
    let classes = &info.ammo_classes;
    if let Some(fmj_ammo) = get(&d.fmj_ammo) {
        fmj_ammo.set_text(&actor.inventory.ammo_count(&classes[0]).to_string());
    }
    if let Some(ap_ammo) = get(&d.ap_ammo) {
        ap_ammo.set_text(&if classes.len() > 1 {
            actor.inventory.ammo_count(&classes[1]).to_string()
        } else {
            String::new()
        });
    }
    if let Some(fire_mode) = get(&d.fire_mode) {
        // The weapon's current queue size, with -1 for automatic ("A"). Before it's in
        // hand, its first mode.
        let mut mode = strtol(&get_item(&info.fire_modes, 0, ',')).0;
        if info.fire_modes.is_empty() {
            mode = -1;
        }
        if actor
            .weapon
            .bound_item()
            .is_some_and(|bound| Rc::ptr_eq(bound, item))
        {
            mode = actor.weapon.fire_mode();
        }
        fire_mode.set_text(&if mode < 0 {
            "A".to_string()
        } else {
            mode.to_string()
        });
    }
    let kind = item.borrow().ammo_type.clamp(0, classes.len() as i32 - 1);
    let ammo = actor
        .inventory
        .catalogue()
        .and_then(|catalogue| catalogue.get(&classes[kind as usize]));
    if let (Some(ammo), Some(weapon_icon)) = (ammo, get(&d.weapon_icon)) {
        set_equipment_icon(&weapon_icon, &ammo);
    }
}

fn draw_crosshair(d: &HudData) {
    // `CHUDCrosshair`: four lines around the screen's centre, apart by the weapon's
    // spread.
    let Some(actor) = d.actor.borrow().clone() else {
        return;
    };
    let actor = actor.borrow();
    if actor.condition.is_dead() || actor.weapon.params().is_none() || actor.weapon.zoomed() {
        return;
    }
    if !d.crosshair_loaded.get() {
        d.crosshair_loaded.set(true);
        if let Some(ini) = actor
            .inventory
            .catalogue()
            .and_then(|catalogue| catalogue.ini())
        {
            let f = |line: &str, v: &Cell<f32>| {
                if let Some(t) = ini.read_string("hud_cursor", line) {
                    v.set(atof(t) as f32);
                }
            };
            f("cross_length", &d.cross_length);
            f("min_radius", &d.min_radius);
            f("max_radius", &d.max_radius);
            if let Some(c) = ini.read_string("hud_cursor", "cross_color") {
                let part = |i: u32, fallback: f32| {
                    let p = get_item(c, i, ',');
                    if p.is_empty() {
                        fallback
                    } else {
                        atof(&p) as f32
                    }
                };
                let b = |v: f32| f32_to_u32(clamp_f32(v, 0.0, 1.0) * 255.0 + 0.5);
                d.cross_color.set(
                    (b(part(3, 1.0)) << 24)
                        | (b(part(0, 0.7)) << 16)
                        | (b(part(1, 0.7)) << 8)
                        | b(part(2, 0.7)),
                );
            }
        }
    }
    let Some(view_fov) = with_ui(|ui| ui.view_fov) else {
        return;
    };
    let (width, height) = (BASE_WIDTH, BASE_HEIGHT);
    let (cx, cy) = (width * 0.5, height * 0.5);
    // `SetDispersion`: the spread at the near plane (0.2 m) through the projection,
    // in screen widths.
    let tan_half = (clamp_f32(view_fov, 10.0, 170.0) * std::f32::consts::PI / 360.0).tan();
    let radius_pixels =
        (0.2 * actor.weapon.current_dispersion().sin() / tan_half).abs() * width * 0.5;
    let (min_radius, max_radius) = (d.min_radius.get(), d.max_radius.get());
    let length = d.cross_length.get() * width;
    let r = clamp_f32(radius_pixels, min_radius * width, max_radius * width) + min_radius * width;
    let thick = 1.0;
    let color = d.cross_color.get();
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        let quad = DrawQuad {
            texture: "$white".to_string(),
            screen: Rect::new(
                min_f32(x1, x2),
                min_f32(y1, y2),
                max_f32(x1, x2) + if x1 == x2 { thick } else { 0.0 },
                max_f32(y1, y2) + if y1 == y2 { thick } else { 0.0 },
            ),
            texels: Rect::new(0.0, 0.0, -1.0, -1.0),
            color,
            ..DrawQuad::default()
        };
        with_ui(|ui| ui.add_quad(quad));
    };
    line(cx, cy + r, cx, cy + r + length);
    line(cx, cy - r - length, cx, cy - r);
    line(cx + r, cy, cx + r + length, cy);
    line(cx - r - length, cy, cx - r, cy);
    line(cx - 0.5, cy, cx + 0.5, cy);
}

/// `CUIMainIngameWnd`'s methods that are not virtual.
pub trait HudExt: Window {
    fn hud(&self) -> &HudData {
        data::<HudData>(self.as_window())
    }

    /// Builds the HUD from maingame.xml. Returns false if the file isn't there.
    fn init_hud(&self) -> bool {
        let this = self.as_window();
        let d = self.hud();
        let mut xml = XmlReader::new();
        if !with_ui(|ui| ui.load_xml(&mut xml, "maingame.xml", "ui")).unwrap_or(false) {
            return false;
        }
        xml_init::init_window(&xml, "main", 0, this, true);

        // The warning circles (`CUIMainIngameWnd::Init`): their textures come with the
        // level.
        *d.starvation.borrow_mut() =
            xml_init::create_static(&xml, "indicator_starvation", Some(this), 0);
        *d.helmet_broken.borrow_mut() =
            xml_init::create_static(&xml, "indicator_helmet_broken", Some(this), 0);
        *d.outfit_broken.borrow_mut() =
            xml_init::create_static(&xml, "indicator_outfit_broken", Some(this), 0);
        *d.weapon_broken.borrow_mut() =
            xml_init::create_static(&xml, "indicator_weapon_broken", Some(this), 0);
        *d.overweight.borrow_mut() =
            xml_init::create_static(&xml, "indicator_overweight", Some(this), 0);
        *d.radiation.borrow_mut() =
            xml_init::create_static(&xml, "indicator_radiation", Some(this), 0);
        *d.bleeding.borrow_mut() =
            xml_init::create_static(&xml, "indicator_bleeding", Some(this), 0);
        for part in [
            &d.starvation,
            &d.helmet_broken,
            &d.outfit_broken,
            &d.weapon_broken,
            &d.overweight,
            &d.radiation,
            &d.bleeding,
        ] {
            if let Some(s) = get(part) {
                s.set_stretch_texture(true);
                s.show(false);
            }
        }

        const BOOSTERS: [&str; 8] = [
            "indicator_booster_psy",
            "indicator_booster_radia",
            "indicator_booster_chem",
            "indicator_booster_wound",
            "indicator_booster_weight",
            "indicator_booster_health",
            "indicator_booster_power",
            "indicator_booster_rad",
        ];
        for (part, name) in d.boosters.iter().zip(BOOSTERS) {
            let booster = xml_init::create_static(&xml, name, Some(this), 0);
            if let Some(booster) = &booster {
                booster.show(false);
            }
            *part.borrow_mut() = booster;
        }

        for i in 0..4 {
            let slot = format!("quick_slot{}", i);
            let icon = xml_init::create_static(&xml, &slot, Some(this), 0);
            if let Some(icon) = &icon {
                icon.set_stretch_texture(true);
                *d.quick_counters[i].borrow_mut() =
                    xml_init::create_static(&xml, &format!("{}:counter", slot), Some(&**icon), 0);
            }
            *d.quick_icons[i].borrow_mut() = icon;
            *d.quick_texts[i].borrow_mut() =
                xml_init::create_static(&xml, &format!("{}_text", slot), Some(this), 0);
        }

        // `CUIHudStatesWnd`: the panel in the bottom right.
        if let Some(states) = xml_init::create_window(&xml, "hud_states", Some(this)) {
            let _scope = XmlScope::new(&xml, xml.navigate_to_node("hud_states", 0));
            let states = Some(&*states);
            xml_init::create_static(&xml, "back", states, 0);
            *d.health.borrow_mut() =
                xml_init::create_progress_bar(&xml, "progress_bar_health", states);
            *d.stamina.borrow_mut() =
                xml_init::create_progress_bar(&xml, "progress_bar_stamina", states);
            *d.cur_ammo.borrow_mut() = xml_init::create_static(&xml, "static_cur_ammo", states, 0);
            *d.fmj_ammo.borrow_mut() = xml_init::create_static(&xml, "static_fmj_ammo", states, 0);
            *d.ap_ammo.borrow_mut() = xml_init::create_static(&xml, "static_ap_ammo", states, 0);
            *d.grenade.borrow_mut() = xml_init::create_static(&xml, "static_grenade", states, 0);
            *d.weapon_icon.borrow_mut() =
                xml_init::create_static(&xml, "static_wpn_icon", states, 0);
            *d.fire_mode.borrow_mut() =
                xml_init::create_static(&xml, "static_fire_mode", states, 0);
            if let Some(weapon_icon) = get(&d.weapon_icon) {
                weapon_icon.set_stretch_texture(true);
            }
        }
        // `CUIMainIngameWnd`'s pick-up icon: the item the player looks at, near the
        // crosshair.
        let pickup = xml_init::create_static(&xml, "pick_up_item", Some(this), 0);
        if let Some(pickup) = &pickup {
            d.pickup_rect.set(pickup.get_wnd_rect());
            pickup.show(false);
        }
        *d.pickup_icon.borrow_mut() = pickup;
        // The tip for what the use key would do (`UIStaticQuickHelp`).
        let quick_info = xml_init::create_static(&xml, "quick_info", Some(this), 0);
        if let Some(quick_info) = &quick_info {
            quick_info.show(false);
        }
        *d.quick_info.borrow_mut() = quick_info;
        d.use_tip.borrow_mut().clear();
        self.update_quick_slots();
        true
    }

    fn set_hud_actor(&self, actor: Option<ActorRef>) {
        *self.hud().actor.borrow_mut() = actor;
    }

    /// Shows the item the player can pick up (its icon near the crosshair), or
    /// `None` for none.
    fn set_pickup_item(&self, info: Option<&ItemInfo>) {
        // `UpdatePickUpItem`: the icon scaled down (never up) to fit the static's size,
        // centred in it, and a little faded.
        let d = self.hud();
        let Some(icon) = get(&d.pickup_icon) else {
            return;
        };
        let Some(info) = info else {
            icon.show(false);
            return;
        };
        let rect = d.pickup_rect.get();
        let (w, h) = (
            info.grid_width as f32 * ICON_CELL,
            info.grid_height as f32 * ICON_CELL,
        );
        let scale = min_f32(
            min_f32(rect.width() / w, 1.0),
            min_f32(rect.height() / h, 1.0),
        );
        // `get_current_kx`: 4:3 widths on a 16:9 screen.
        let kx = if with_ui(|ui| ui.widescreen).unwrap_or(false) {
            0.8
        } else {
            1.0
        };
        let (iw, ih) = (w * scale * kx, h * scale);
        icon.init_texture("ui\\ui_icon_equipment");
        icon.set_texture_rect(icon_rect(info));
        icon.set_stretch_texture(true);
        let (x, y) = (
            rect.x1 + (rect.width() - iw) / 2.0,
            rect.y1 + (rect.height() - ih) / 2.0,
        );
        icon.set_wnd_rect(Rect::new(x, y, x + iw, y + ih));
        icon.set_texture_color(0xC0FF_FFFF);
        icon.show(true);
    }

    /// Shows what the use key would do with what the player looks at, as a string
    /// table id ("character_use": Speak (F), "dead_character_use",
    /// "inventory_item_use", or a box's or a script's own tip), written at
    /// maingame.xml's `quick_info`. Empty for nothing (`CUIMainIngameWnd`'s
    /// `UIStaticQuickHelp`, `CActor::GetDefaultActionForObject`).
    fn set_use_tip(&self, string_id: &str) {
        let d = self.hud();
        if string_id == *d.use_tip.borrow() {
            return;
        }
        *d.use_tip.borrow_mut() = string_id.to_string();
        let Some(quick_info) = get(&d.quick_info) else {
            return;
        };
        quick_info.show(!string_id.is_empty());
        if !string_id.is_empty() {
            quick_info.set_text(
                &with_ui(|ui| ui.strings.translate(string_id))
                    .unwrap_or_else(|| string_id.to_string()),
            );
        }
    }

    fn use_tip(&self) -> String {
        self.hud().use_tip.borrow().clone()
    }

    /// Updates the quick slots' icons and counts (also drawn by the inventory).
    fn update_quick_slots(&self) {
        let d = self.hud();
        for (i, text) in d.quick_texts.iter().enumerate() {
            let Some(text) = get(text) else { continue };
            if !has_ui() {
                continue;
            }
            // The key's name, three letters at most ("F1,": up to the comma).
            let mut key: String =
                with_ui(|ui| ui.strings.translate(&format!("quick_use_str_{}", i + 1)))
                    .unwrap_or_default()
                    .chars()
                    .take(3)
                    .collect();
            if key.chars().count() == 3 && key.ends_with(',') {
                key.pop();
            }
            text.set_text(&key);
        }
        let Some(actor) = d.actor.borrow().clone() else {
            return;
        };
        let actor = actor.borrow();
        for (i, slot) in d.quick_icons.iter().enumerate() {
            let Some(slot) = get(slot) else { continue };
            let section = &actor.quick_slots[i];
            let info = if section.is_empty() {
                None
            } else {
                actor
                    .inventory
                    .catalogue()
                    .and_then(|catalogue| catalogue.get(section))
            };
            let counter = get(&d.quick_counters[i]);
            let Some(info) = info else {
                slot.texture_off();
                if let Some(counter) = counter {
                    counter.show(false);
                }
                continue;
            };
            let mut count = 0i32;
            for it in actor.inventory.all() {
                let it = it.borrow();
                if it.section == *section {
                    count = count.wrapping_add(it.portions.max(1));
                }
            }
            slot.init_texture("ui\\ui_icon_equipment");
            slot.set_texture_rect(icon_rect(&info));
            slot.set_stretch_texture(true);
            slot.texture_on();
            slot.set_texture_color(if count != 0 {
                WHITE
            } else {
                color_argb(100, 255, 255, 255)
            });
            if let Some(counter) = counter {
                counter.set_text(&format!("x{}", count));
                counter.show(true);
                counter.set_texture_color(if count != 0 {
                    WHITE
                } else {
                    color_argb(0, 255, 255, 255)
                });
                counter.set_text_color(if count != 0 {
                    WHITE
                } else {
                    color_argb(0, 255, 255, 255)
                });
            }
        }
    }
}

impl<T: Window + ?Sized> HudExt for T {}

/// Draws the windows, then the crosshair (`CHUDCrosshair`) while a weapon is in
/// hand and not zoomed.
pub fn hud_draw(this: &dyn Window) {
    window_draw(this);
    draw_crosshair(data::<HudData>(this));
}

pub fn hud_update(this: &dyn Window) {
    let d = data::<HudData>(this);
    let actor = d.actor.borrow().clone();
    if let Some(actor) = actor {
        let (health, power) = {
            let actor = actor.borrow();
            (actor.condition.health, actor.condition.power)
        };
        if let Some(bar) = get(&d.health) {
            bar.set_progress_pos((health * 100.0 * 35.0).ceil() / 35.0);
        }
        if let Some(bar) = get(&d.stamina) {
            bar.set_progress_pos((power * 100.0 * 35.0).ceil() / 35.0);
        }
        update_indicators(d, &actor);
        update_boosters(d, &actor);
        update_active_item(d, &actor);
        this.update_quick_slots();
    }
    window_update(this);
}

window_type! {
    /// `CUIMainIngameWnd`.
    pub struct Hud { hud: HudData }
    update => hud_update,
    draw => hud_draw,
}

impl Hud {
    pub fn new() -> Rc<Hud> {
        make(Hud {
            base: WindowBase::new("CUIMainIngameWnd"),
            hud: HudData::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::actor::Actor;
    use crate::game::items::ItemCatalogue;
    use crate::ini::{Ini, NoFiles};
    use crate::ui::core::{Context, FileSystem, load_ui};
    use std::cell::RefCell;

    #[test]
    fn the_hud_shows_the_actor() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/ui/maingame.xml" => Some(
                    "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><indicator_bleeding x=\"20\" y=\"500\" width=\"32\" height=\"32\"/>\
                     <indicator_weapon_broken x=\"60\" y=\"500\" width=\"32\" height=\"32\"/>\
                     <quick_slot0 x=\"300\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"/></quick_slot0>\
                     <quick_slot0_text x=\"300\" y=\"745\" width=\"40\" height=\"14\"/>\
                     <hud_states x=\"800\" y=\"600\" width=\"220\" height=\"160\"><progress_bar_health x=\"10\" y=\"10\" width=\"150\" height=\"10\" horz=\"1\" min=\"0\" max=\"100\"><progress/></progress_bar_health>\
                     <static_cur_ammo x=\"10\" y=\"50\" width=\"40\" height=\"22\"/><static_fmj_ammo x=\"60\" y=\"50\" width=\"40\" height=\"16\"/><static_fire_mode x=\"10\" y=\"80\" width=\"30\" height=\"16\"/></hud_states>\
                     <pick_up_item x=\"437\" y=\"400\" width=\"150\" height=\"100\"/><quick_info x=\"1\" y=\"650\" width=\"1022\" height=\"40\"/></w>"
                        .to_string(),
                ),
                "configs/text/eng/st.xml" => Some("<string_table><string id=\"quick_use_str_1\"><text>F1, first</text></string><string id=\"character_use\"><text>Speak (F)</text></string></string_table>".to_string()),
                _ => None,
            }
            }),
            list: Rc::new(|folder: &str, _| {
                if folder == "configs/text/eng" {
                    vec!["st.xml".to_string()]
                } else {
                    Vec::new()
                }
            }),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let system = Rc::new(Ini::parse(
            "[inventory]\nmax_belt = 5\n[actor]\n[med]\nclass = S_FOOD\ninv_grid_x = 1\neat_portions_num = 2\n[ammo]\nclass = AMMO_S\ninv_grid_x = 3\nbox_size = 30\n\
             [gun]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\nslot = 1\nammo_mag_size = 8\nammo_class = ammo\nfire_modes = 1, -1\n",
            "",
            &NoFiles,
        ));
        let catalogue = Rc::new(ItemCatalogue::new(Some(system)));
        let actor: ActorRef = Rc::new(RefCell::new(Actor::default()));
        actor.borrow_mut().new_game(&catalogue, None);
        let hud: Wnd = Hud::new();
        assert!(hud.init_hud());
        hud.set_hud_actor(Some(actor.clone()));
        let d = hud.hud();
        let part = |part: &Part| get(part).unwrap();

        hud.update();
        assert!(
            !part(&d.bleeding).is_shown()
                && !part(&d.cur_ammo).is_shown()
                && part(&d.quick_texts[0]).get_text() == "F1",
            "nothing in hand, nothing wrong; the key up to its comma"
        );

        {
            let mut actor = actor.borrow_mut();
            let gun = actor.inventory.add("gun", true).unwrap();
            gun.borrow_mut().ammo = 5;
            gun.borrow_mut().condition = 0.4;
            actor.inventory.add_ammo("ammo", 42);
            actor.inventory.add("med", false);
            actor.quick_slots[0] = "med".to_string();
            actor.select_slot(INV_SLOT_2);
            actor.condition.bleeding = 0.5;
            actor.condition.health = 0.5;
        }
        hud.update();
        assert!(
            part(&d.cur_ammo).is_shown()
                && part(&d.cur_ammo).get_text() == "5"
                && part(&d.fmj_ammo).get_text() == "42"
                && part(&d.fire_mode).get_text() == "1",
            "the gun's rounds, the rounds carried, its first fire mode"
        );
        assert!(
            part(&d.bleeding).is_shown()
                && part(&d.bleeding).st().item.borrow().texture()
                    == "ui_inGame2_circle_bloodloose_yellow"
        );
        assert_eq!(
            part(&d.weapon_broken).st().item.borrow().texture(),
            "ui_inGame2_circle_Gunbroken_yellow"
        );
        assert!((part(&d.health).get_progress_pos() - 50.0).abs() < 0.03);
        assert!(
            part(&d.quick_counters[0]).get_text() == "x2"
                && part(&d.quick_icons[0]).get_texture_rect() == Rect::new(50.0, 0.0, 100.0, 50.0),
            "two portions of the quick slot's food, with its icon"
        );

        hud.set_use_tip("character_use");
        assert!(
            part(&d.quick_info).is_shown()
                && part(&d.quick_info).get_text() == "Speak (F)"
                && hud.use_tip() == "character_use"
        );
        hud.set_use_tip("");
        assert!(!part(&d.quick_info).is_shown());

        // The icon of what can be picked up: 100 x 50 texels, fitted into 150 x 100
        // unscaled.
        let info = catalogue.get("gun").unwrap();
        hud.set_pickup_item(Some(&info));
        assert_eq!(
            part(&d.pickup_icon).get_wnd_rect(),
            Rect::new(462.0, 425.0, 562.0, 475.0)
        );
        hud.set_pickup_item(None);
        assert!(!part(&d.pickup_icon).is_shown());
        window_destroy(&*hud);
    }
}
