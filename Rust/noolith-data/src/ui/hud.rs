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
use crate::ini::{Ini, get_item};
use crate::text::{atof, strtof, strtol};
use crate::ui::controls::*;
use crate::ui::core::{
    BASE_HEIGHT, BASE_WIDTH, Color, DrawQuad, Rect, Vec2, WHITE, color_argb, has_ui, with_ui,
};
use crate::ui::pda::{LevelMap, MapSpot};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init::{self, XmlScope};
use crate::window_type;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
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
    // `hud_states` and SoC HUD boxes/indicators.
    health: Part,
    armor: Part,
    stamina: Part,
    soc_armor_box: Part,
    soc_weapon_box: Part,
    soc_radiation: Part,
    soc_bleeding: Part,
    soc_starvation: Part,
    soc_psy: Part,
    soc_jammed: Part,
    cur_ammo: Part,
    fmj_ammo: Part,
    ap_ammo: Part,
    ammo_combined: Part,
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
    // `CUIZoneMap` (zone_map.xml).
    minimap_present: Cell<bool>,
    minimap_rounded: Cell<bool>,
    minimap_levels: RefCell<Vec<LevelMap>>,
    minimap_spots: RefCell<Vec<MapSpot>>,
    minimap_looks: RefCell<BTreeMap<String, (String, Vec2, Color)>>,
    minimap_spots_xml: RefCell<Option<Rc<XmlReader>>>,
    minimap_frame: Cell<Rect>,
    minimap_back_rect: Cell<Rect>,
    minimap_back_tex: RefCell<String>,
    minimap_compass_rect: Cell<Rect>,
    minimap_compass_tex: RefCell<String>,
    minimap_center_rect: Cell<Rect>,
    minimap_center_tex: RefCell<String>,
    minimap_clock: Part,
    minimap_counter: Part,
    minimap_time: Cell<u64>,
    minimap_contacts: Cell<u32>,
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
            armor: Part::default(),
            stamina: Part::default(),
            soc_armor_box: Part::default(),
            soc_weapon_box: Part::default(),
            soc_radiation: Part::default(),
            soc_bleeding: Part::default(),
            soc_starvation: Part::default(),
            soc_psy: Part::default(),
            soc_jammed: Part::default(),
            cur_ammo: Part::default(),
            fmj_ammo: Part::default(),
            ap_ammo: Part::default(),
            ammo_combined: Part::default(),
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
            minimap_present: Cell::new(false),
            minimap_rounded: Cell::new(true),
            minimap_levels: RefCell::new(Vec::new()),
            minimap_spots: RefCell::new(Vec::new()),
            minimap_looks: RefCell::new(BTreeMap::new()),
            minimap_spots_xml: RefCell::new(None),
            minimap_frame: Cell::new(Rect::new(26.0, 26.0, 192.0, 192.0)),
            minimap_back_rect: Cell::new(Rect::new(9.0, 6.0, 210.0, 210.0)),
            minimap_back_tex: RefCell::new(String::new()),
            minimap_compass_rect: Cell::new(Rect::new(28.0, 20.0, 37.0, 50.0)),
            minimap_compass_tex: RefCell::new(String::new()),
            minimap_center_rect: Cell::new(Rect::new(107.0, 107.0, 111.0, 111.0)),
            minimap_center_tex: RefCell::new(String::new()),
            minimap_clock: Part::default(),
            minimap_counter: Part::default(),
            minimap_time: Cell::new(0),
            minimap_contacts: Cell::new(0),
        }
    }
}

fn get(part: &Part) -> Option<Wnd> {
    part.borrow().clone()
}

fn set_text_fmt(wnd: &Wnd, args: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let mut buf = [0u8; 48];
    let mut cursor = std::io::Cursor::new(&mut buf[..]);
    if cursor.write_fmt(args).is_ok() {
        let pos = cursor.position() as usize;
        if let Ok(s) = std::str::from_utf8(&buf[..pos]) {
            wnd.set_text(s);
            return;
        }
    }
    wnd.set_text(&args.to_string());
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
    let suffix = COLOURS[level.min(3) as usize];
    let mut buf = [0u8; 64];
    let total = base.len() + suffix.len();
    if total <= buf.len() {
        buf[..base.len()].copy_from_slice(base.as_bytes());
        buf[base.len()..total].copy_from_slice(suffix.as_bytes());
        if let Ok(name) = std::str::from_utf8(&buf[..total]) {
            indicator.init_texture(name);
            indicator.set_stretch_texture(true);
            indicator.show(true);
            return;
        }
    }
    indicator.init_texture(&format!("{base}{suffix}"));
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
        (&d.ammo_combined, false),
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
    if icon.st().item.borrow().texture() != "ui\\ui_icon_equipment" {
        icon.init_texture("ui\\ui_icon_equipment");
    }
    icon.set_texture_rect(icon_rect(info));
    icon.set_stretch_texture(true);
}

/// Grenades in hand: how many of the kind the actor has, and its icon.
fn show_grenades(d: &HudData, actor: &Actor, item: &ItemRef, info: &ItemInfo) {
    let n = {
        let borrowed = item.borrow();
        let section = borrowed.section.as_str();
        actor
            .inventory
            .items()
            .iter()
            .filter(|i| {
                let i = i.borrow();
                i.info
                    .as_ref()
                    .is_some_and(|info| info.kind == ItemKind::Grenade)
                    && i.section == section
            })
            .count()
    };
    if let Some(cur_ammo) = get(&d.cur_ammo) {
        set_text_fmt(&cur_ammo, format_args!("{n}"));
    }
    if let Some(ammo_combined) = get(&d.ammo_combined) {
        set_text_fmt(&ammo_combined, format_args!("{n}"));
    }
    if let Some(fmj_ammo) = get(&d.fmj_ammo) {
        fmj_ammo.set_text("");
    }
    if let Some(weapon_icon) = get(&d.weapon_icon) {
        set_equipment_icon(&weapon_icon, info);
    }
}

/// A weapon in hand: the magazine, the ammo of its first two kinds, the fire
/// mode, and the icon of the ammo it's loaded with (or the under-barrel grenade
/// when GL mode is active).
fn show_weapon(d: &HudData, actor: &Actor, item: &ItemRef, info: &ItemInfo) {
    let has_gl = actor
        .weapon
        .params()
        .is_some_and(|p| p.has_grenade_launcher(item.borrow().addons));
    let gl_mode = has_gl && item.borrow().gl_mode && !info.grenade_classes.is_empty();
    if let Some(grenade) = get(&d.grenade) {
        grenade.show(has_gl);
    }
    if gl_mode {
        if let Some(cur_ammo) = get(&d.cur_ammo) {
            set_text_fmt(&cur_ammo, format_args!("{}", item.borrow().grenade_ammo));
        }
        let g_classes = &info.grenade_classes;
        if let Some(fmj_ammo) = get(&d.fmj_ammo) {
            set_text_fmt(
                &fmj_ammo,
                format_args!("{}", actor.inventory.ammo_count(&g_classes[0])),
            );
        }
        if let Some(ap_ammo) = get(&d.ap_ammo) {
            if g_classes.len() > 1 {
                set_text_fmt(
                    &ap_ammo,
                    format_args!("{}", actor.inventory.ammo_count(&g_classes[1])),
                );
            } else {
                ap_ammo.set_text("");
            }
        }
        if let Some(fire_mode) = get(&d.fire_mode) {
            fire_mode.show(false);
        }
        let g_kind = item
            .borrow()
            .grenade_type
            .clamp(0, g_classes.len() as i32 - 1);
        if let Some(ammo_combined) = get(&d.ammo_combined) {
            let total_g = actor.inventory.ammo_count(&g_classes[g_kind as usize]);
            set_text_fmt(
                &ammo_combined,
                format_args!("{}/{total_g}", item.borrow().grenade_ammo),
            );
        }
        let ammo = actor
            .inventory
            .catalogue()
            .and_then(|c| c.get(&g_classes[g_kind as usize]));
        if let (Some(ammo), Some(weapon_icon)) = (ammo, get(&d.weapon_icon)) {
            set_equipment_icon(&weapon_icon, &ammo);
        }
        return;
    }
    if let Some(cur_ammo) = get(&d.cur_ammo) {
        set_text_fmt(&cur_ammo, format_args!("{}", item.borrow().ammo));
    }
    let classes = &info.ammo_classes;
    if classes.is_empty() {
        if let Some(ammo_combined) = get(&d.ammo_combined) {
            set_text_fmt(&ammo_combined, format_args!("{}", item.borrow().ammo));
        }
        return;
    }
    let kind = item.borrow().ammo_type.clamp(0, classes.len() as i32 - 1);
    if let Some(ammo_combined) = get(&d.ammo_combined) {
        let total = actor.inventory.ammo_count(&classes[kind as usize]);
        set_text_fmt(
            &ammo_combined,
            format_args!("{}/{total}", item.borrow().ammo),
        );
    }
    if let Some(fmj_ammo) = get(&d.fmj_ammo) {
        set_text_fmt(
            &fmj_ammo,
            format_args!("{}", actor.inventory.ammo_count(&classes[0])),
        );
    }
    if let Some(ap_ammo) = get(&d.ap_ammo) {
        if classes.len() > 1 {
            set_text_fmt(
                &ap_ammo,
                format_args!("{}", actor.inventory.ammo_count(&classes[1])),
            );
        } else {
            ap_ammo.set_text("");
        }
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
        if mode < 0 {
            fire_mode.set_text("A");
        } else {
            set_text_fmt(&fire_mode, format_args!("{mode}"));
        }
    }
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
            let slot = format!("quick_slot{i}");
            let icon = xml_init::create_static(&xml, &slot, Some(this), 0);
            if let Some(icon) = &icon {
                icon.set_stretch_texture(true);
                *d.quick_counters[i].borrow_mut() =
                    xml_init::create_static(&xml, &format!("{slot}:counter"), Some(&**icon), 0);
            }
            *d.quick_icons[i].borrow_mut() = icon;
            *d.quick_texts[i].borrow_mut() =
                xml_init::create_static(&xml, &format!("{slot}_text"), Some(this), 0);
        }

        // `CUIHudStatesWnd`: the panel in the bottom right (CoP/CS), or SoC's
        // top-level statics + motion_icon.xml.
        if let Some(states) = xml_init::create_window(&xml, "hud_states", Some(this)) {
            let _scope = XmlScope::new(&xml, xml.navigate_to_node("hud_states", 0));
            let states = Some(&*states);
            xml_init::create_static(&xml, "back", states, 0);
            xml_init::create_static(&xml, "back_v", states, 0);
            xml_init::create_static(&xml, "static_armor", states, 0);
            xml_init::create_static(&xml, "back_over_arrow", states, 0);
            *d.health.borrow_mut() =
                xml_init::create_progress_bar(&xml, "progress_bar_health", states);
            *d.armor.borrow_mut() =
                xml_init::create_progress_bar(&xml, "progress_bar_armor", states);
            *d.stamina.borrow_mut() =
                xml_init::create_progress_bar(&xml, "progress_bar_stamina", states);
            *d.cur_ammo.borrow_mut() = xml_init::create_static(&xml, "static_cur_ammo", states, 0);
            *d.fmj_ammo.borrow_mut() = xml_init::create_static(&xml, "static_fmj_ammo", states, 0);
            *d.ap_ammo.borrow_mut() = xml_init::create_static(&xml, "static_ap_ammo", states, 0);
            if d.cur_ammo.borrow().is_none() {
                *d.ammo_combined.borrow_mut() =
                    xml_init::create_static(&xml, "static_ammo", states, 0);
            }
            *d.grenade.borrow_mut() = xml_init::create_static(&xml, "static_grenade", states, 0);
            *d.weapon_icon.borrow_mut() =
                xml_init::create_static(&xml, "static_wpn_icon", states, 0);
            *d.fire_mode.borrow_mut() =
                xml_init::create_static(&xml, "static_fire_mode", states, 0);
            if let Some(weapon_icon) = get(&d.weapon_icon) {
                weapon_icon.set_stretch_texture(true);
            }
        } else {
            init_soc_hud(this, d, &xml);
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
        init_minimap(this, d);
        if d.minimap_counter.borrow().is_none() {
            *d.minimap_counter.borrow_mut() =
                xml_init::create_static(&xml, "static_pda_online", Some(this), 0);
        }
        self.update_quick_slots();
        true
    }

    fn set_minimap_state(&self, game_time: u64, contacts: u32, spots: Vec<MapSpot>) {
        let d = self.hud();
        d.minimap_time.set(game_time);
        d.minimap_contacts.set(contacts);
        *d.minimap_spots.borrow_mut() = spots;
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
        const QUICK_IDS: [&str; 4] = [
            "quick_use_str_1",
            "quick_use_str_2",
            "quick_use_str_3",
            "quick_use_str_4",
        ];
        let d = self.hud();
        for (i, text) in d.quick_texts.iter().enumerate() {
            let Some(text) = get(text) else { continue };
            if !has_ui() {
                continue;
            }
            // The key's name, three letters at most ("F1,": up to the comma).
            let mut key: String = with_ui(|ui| ui.strings.translate(QUICK_IDS[i]))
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
        let inv_items = actor.inventory.items();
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
            for it in inv_items {
                let it = it.borrow();
                if it.section == *section {
                    count = count.wrapping_add(it.portions.max(1));
                }
            }
            set_equipment_icon(&slot, &info);
            slot.texture_on();
            slot.set_texture_color(if count != 0 {
                WHITE
            } else {
                color_argb(100, 255, 255, 255)
            });
            if let Some(counter) = counter {
                set_text_fmt(&counter, format_args!("x{count}"));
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

fn init_soc_hud(this: &dyn Window, d: &HudData, xml: &XmlReader) {
    if let Some(hb) = xml_init::create_static(xml, "static_health", Some(this), 0) {
        *d.health.borrow_mut() =
            xml_init::create_progress_bar(xml, "progress_bar_health", Some(&*hb));
    }
    if let Some(ab) = xml_init::create_static(xml, "static_armor", Some(this), 0) {
        *d.armor.borrow_mut() =
            xml_init::create_progress_bar(xml, "progress_bar_armor", Some(&*ab));
        *d.soc_armor_box.borrow_mut() = Some(ab);
    }
    if let Some(wb) = xml_init::create_static(xml, "static_weapon", Some(this), 0) {
        *d.ammo_combined.borrow_mut() = xml_init::create_static(xml, "static_ammo", Some(&*wb), 0);
        *d.weapon_icon.borrow_mut() =
            xml_init::create_static(xml, "static_wpn_icon", Some(&*wb), 0);
        if let Some(wi) = get(&d.weapon_icon) {
            wi.set_stretch_texture(true);
        }
        *d.soc_weapon_box.borrow_mut() = Some(wb);
    }
    for (idx, (slot, tag)) in [
        (&d.soc_jammed, "weapon_jammed_static"),
        (&d.soc_radiation, "radiation_static"),
        (&d.soc_bleeding, "wound_static"),
        (&d.soc_starvation, "starvation_static"),
        (&d.soc_psy, "psy_health_static"),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(icon) = xml_init::create_static(xml, tag, Some(this), 0) {
            let y = 120.0 + idx as f32 * 68.0;
            icon.set_wnd_rect(Rect::new(955.0, y, 1019.0, y + 64.0));
            icon.set_stretch_texture(true);
            icon.show(false);
            *slot.borrow_mut() = Some(icon);
        }
    }
    let mut mxml = XmlReader::new();
    if with_ui(|ui| ui.load_xml(&mut mxml, "motion_icon.xml", "ui")).unwrap_or(false)
        && let Some(bg) = xml_init::create_static(&mxml, "background", Some(this), 0)
    {
        xml_init::create_static(&mxml, "state_normal", Some(&*bg), 0);
        *d.stamina.borrow_mut() =
            xml_init::create_progress_bar(&mxml, "power_progress", Some(&*bg));
        xml_init::create_progress_bar(&mxml, "luminosity_progress", Some(&*bg));
        xml_init::create_progress_bar(&mxml, "noise_progress", Some(&*bg));
    }
}

fn update_soc_indicators(d: &HudData, actor: &ActorRef) {
    let tint = |slot: &Part, level: i32| {
        let Some(w) = get(slot) else { return };
        if level <= 0 {
            w.show(false);
            return;
        }
        let col = match level {
            1 => color_argb(255, 0, 255, 0),
            2 => color_argb(255, 255, 255, 0),
            _ => color_argb(255, 255, 40, 0),
        };
        w.set_texture_color(col);
        w.show(true);
    };
    let a = actor.borrow();
    let c = &a.condition;
    let lvl = |v: f32| {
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
    tint(&d.soc_radiation, lvl(c.radiation));
    tint(&d.soc_bleeding, lvl(c.bleeding));
    tint(&d.soc_psy, lvl(1.0 - c.psy_health));
    tint(
        &d.soc_starvation,
        if c.satiety < 0.25 {
            3
        } else if c.satiety < 0.5 {
            1
        } else {
            0
        },
    );
    let jammed = a
        .active_item()
        .is_some_and(|it| it.borrow().condition < 0.35);
    tint(&d.soc_jammed, if jammed { 2 } else { 0 });
}

fn parse_hud_rect(s: &str) -> Option<Rect> {
    let mut v = [0.0f32; 4];
    let mut p = s;
    for (i, value) in v.iter_mut().enumerate() {
        if i > 0 {
            let skipped = p.trim_start_matches(|c: char| !"0123456789.-".contains(c));
            if skipped.len() == p.len() {
                return None;
            }
            p = skipped;
        }
        let (number, length) = strtof(p);
        if length == 0 {
            return None;
        }
        *value = number;
        p = &p[length..];
    }
    Some(Rect::new(v[0], v[1], v[2], v[3]))
}

fn init_minimap_layout(this: &dyn Window, d: &HudData, zxml: &XmlReader, kx: f32) {
    let raw_back_h = zxml.read_attrib_flt("minimap:background", 0, "height", 0.30);
    if raw_back_h > 2.0 {
        d.minimap_rounded.set(false);
        let bx = zxml.read_attrib_flt("minimap:background", 0, "x", 4.0);
        let by = zxml.read_attrib_flt("minimap:background", 0, "y", 3.0);
        let bw = zxml.read_attrib_flt("minimap:background", 0, "width", 197.0);
        d.minimap_back_rect
            .set(Rect::new(bx, by, bx + bw, by + raw_back_h));
        let fx = zxml.read_attrib_flt("minimap:level_frame", 0, "x", 20.0);
        let fy = zxml.read_attrib_flt("minimap:level_frame", 0, "y", 14.0);
        let fw = zxml.read_attrib_flt("minimap:level_frame", 0, "width", 163.0);
        let fh = zxml.read_attrib_flt("minimap:level_frame", 0, "height", 166.0);
        let frame_rect = Rect::new(fx, fy, fx + fw, fy + fh);
        d.minimap_frame.set(frame_rect);
        let cx = (frame_rect.x1 + frame_rect.x2) * 0.5;
        let cy = (frame_rect.y1 + frame_rect.y2) * 0.5;
        let comp_x = zxml.read_attrib_flt("minimap:compass", 0, "x", 141.0);
        let comp_y = zxml.read_attrib_flt("minimap:compass", 0, "y", 18.0);
        let cw = zxml.read_attrib_flt("minimap:compass", 0, "width", 31.0);
        let ch = zxml.read_attrib_flt("minimap:compass", 0, "height", 31.0);
        d.minimap_compass_rect
            .set(Rect::new(comp_x, comp_y, comp_x + cw, comp_y + ch));
        let ptw = zxml.read_attrib_flt("minimap:center", 0, "width", 4.0) * kx;
        let pth = zxml.read_attrib_flt("minimap:center", 0, "height", 4.0);
        d.minimap_center_rect.set(Rect::new(
            cx - ptw * 0.5,
            cy - pth * 0.5,
            cx + ptw * 0.5,
            cy + pth * 0.5,
        ));
        *d.minimap_clock.borrow_mut() =
            xml_init::create_static(zxml, "minimap:clock_wnd", Some(this), 0);
        if let Some(sc_box) = xml_init::create_static(zxml, "minimap:static_counter", Some(this), 0)
        {
            *d.minimap_counter.borrow_mut() = xml_init::create_static(
                zxml,
                "minimap:static_counter:text_static",
                Some(&*sc_box),
                0,
            );
        } else {
            *d.minimap_counter.borrow_mut() =
                xml_init::create_static(zxml, "minimap:static_counter:text_static", Some(this), 0);
        }
        return;
    }
    d.minimap_rounded.set(true);
    let back_h = raw_back_h * BASE_HEIGHT;
    let back_w = back_h * kx;
    let frame_h = zxml.read_attrib_flt("minimap:level_frame", 0, "height", 0.217) * BASE_HEIGHT;
    let frame_w = frame_h * kx;
    let back_rect = Rect::new(9.0, 6.0, 9.0 + back_w, 6.0 + back_h);
    let cx = (back_rect.x1 + back_rect.x2) * 0.5;
    let cy = (back_rect.y1 + back_rect.y2) * 0.5;
    d.minimap_back_rect.set(back_rect);
    d.minimap_frame.set(Rect::new(
        cx - frame_w * 0.5,
        cy - frame_h * 0.5,
        cx + frame_w * 0.5,
        cy + frame_h * 0.5,
    ));
    let cw = zxml.read_attrib_flt("minimap:compass", 0, "width", 9.0) * kx;
    let ch = zxml.read_attrib_flt("minimap:compass", 0, "height", 30.0);
    let comp_cx = back_rect.x1 + zxml.read_attrib_flt("minimap:compass", 0, "x", 0.15) * back_w;
    let comp_cy = back_rect.y1 + zxml.read_attrib_flt("minimap:compass", 0, "y", 0.11) * back_h;
    d.minimap_compass_rect.set(Rect::new(
        comp_cx - cw * 0.5,
        comp_cy - ch * 0.5,
        comp_cx + cw * 0.5,
        comp_cy + ch * 0.5,
    ));
    let ptw = zxml.read_attrib_flt("minimap:center", 0, "width", 4.0) * kx;
    let pth = zxml.read_attrib_flt("minimap:center", 0, "height", 4.0);
    d.minimap_center_rect.set(Rect::new(
        cx - ptw * 0.5,
        cy - pth * 0.5,
        cx + ptw * 0.5,
        cy + pth * 0.5,
    ));
    let clock = xml_init::create_static(zxml, "minimap:clock_wnd", Some(this), 0);
    if let Some(clock) = &clock {
        let cl_x = back_rect.x1 + zxml.read_attrib_flt("minimap:clock_wnd", 0, "x", 0.15) * back_w;
        let cl_y = back_rect.y1 + zxml.read_attrib_flt("minimap:clock_wnd", 0, "y", 0.86) * back_h;
        clock.set_wnd_rect(Rect::new(cl_x - 20.0, cl_y - 8.0, cl_x + 20.0, cl_y + 8.0));
    }
    *d.minimap_clock.borrow_mut() = clock;
    let counter =
        xml_init::create_static(zxml, "minimap:static_counter:text_static", Some(this), 0);
    if let Some(counter) = &counter {
        let ct_x =
            back_rect.x1 + zxml.read_attrib_flt("minimap:static_counter", 0, "x", 0.94) * back_w;
        let ct_y =
            back_rect.y1 + zxml.read_attrib_flt("minimap:static_counter", 0, "y", 0.50) * back_h;
        counter.set_wnd_rect(Rect::new(ct_x - 9.0, ct_y - 9.0, ct_x + 9.0, ct_y + 9.0));
    }
    *d.minimap_counter.borrow_mut() = counter;
}

fn init_minimap(this: &dyn Window, d: &HudData) {
    let mut zxml = XmlReader::new();
    if !with_ui(|ui| ui.load_xml(&mut zxml, "zone_map.xml", "ui")).unwrap_or(false) {
        d.minimap_present.set(false);
        return;
    }
    let Some(fs) = with_ui(|ui| ui.fs.clone()) else {
        return;
    };
    let kx = if with_ui(|ui| ui.widescreen).unwrap_or(false) {
        0.8
    } else {
        1.0
    };
    *d.minimap_back_tex.borrow_mut() = zxml.read(
        "minimap:background:texture",
        0,
        "ui_inGame2_Radar_main_window",
    );
    *d.minimap_compass_tex.borrow_mut() =
        zxml.read("minimap:compass:texture", 0, "ui_inGame2_Radar_compass");
    *d.minimap_center_tex.borrow_mut() = zxml.read("minimap:center:texture", 0, "ui_minimap_point");
    init_minimap_layout(this, d, &zxml, kx);

    d.minimap_levels.borrow_mut().clear();
    let game = Ini::load("configs/game.ltx", &fs);
    if let Some(s) = game.find_section("level_maps_single") {
        for line in &s.data {
            let level_ltx = Ini::load(&format!("levels/{}/level.ltx", line.name), &fs);
            let (Some(texture), Some(bound_str)) = (
                level_ltx.read_string("level_map", "texture"),
                level_ltx.read_string("level_map", "bound_rect"),
            ) else {
                continue;
            };
            let Some(bound) = parse_hud_rect(bound_str) else {
                continue;
            };
            d.minimap_levels.borrow_mut().push(LevelMap {
                name: line.name.clone(),
                texture: texture.to_string(),
                bound,
                global: Rect::default(),
            });
        }
    }
    let mut spots_xml = XmlReader::new();
    if with_ui(|ui| ui.load_xml(&mut spots_xml, "map_spots.xml", "ui")).unwrap_or(false) {
        *d.minimap_spots_xml.borrow_mut() = Some(Rc::new(spots_xml));
    }
    d.minimap_present.set(true);
}

fn hud_quad(texture: &str, screen: Rect, color: Color, angle: f32) {
    if texture.is_empty() {
        return;
    }
    with_ui(|ui| {
        let (file, texels) = match ui.textures.find(texture) {
            Some(t) => (t.file.clone(), t.scaled_rect()),
            None => (texture.to_string(), Rect::new(0.0, 0.0, -1.0, -1.0)),
        };
        ui.add_quad(DrawQuad {
            texture: file,
            texels,
            screen,
            color,
            angle,
            ..DrawQuad::default()
        });
    });
}

fn minimap_spot_look(d: &HudData, kind: &str) -> Option<(String, Vec2, Color)> {
    if let Some(cached) = d.minimap_looks.borrow().get(kind).cloned() {
        return (!cached.0.is_empty()).then_some(cached);
    }
    let mut entry = (String::new(), Vec2::new(11.0, 11.0), WHITE);
    if let Some(xml) = d.minimap_spots_xml.borrow().clone()
        && !kind.is_empty()
    {
        let mut spot_name = xml.read_attrib(&format!("{kind}:mini_map"), 0, "spot", "");
        if spot_name.is_empty() {
            spot_name = xml.read_attrib(&format!("{kind}:level_map"), 0, "spot", "");
        }
        let node = (!spot_name.is_empty())
            .then(|| xml.navigate_to_node(&spot_name, 0))
            .flatten();
        if node.is_some() {
            entry.1 = Vec2::new(
                xml.read_attrib_flt_of(node, "width", 11.0),
                xml.read_attrib_flt_of(node, "height", 11.0),
            );
            entry.0 = xml.read(&format!("{spot_name}:texture"), 0, "");
            if let Some(tex) = xml.navigate_to_node(&format!("{spot_name}:texture"), 0) {
                let c = |n: &str| (xml.read_attrib_int_of(Some(tex), n, 255) & 255) as Color;
                entry.2 = (c("a") << 24) | (c("r") << 16) | (c("g") << 8) | c("b");
            }
        }
    }
    d.minimap_looks
        .borrow_mut()
        .insert(kind.to_string(), entry.clone());
    (!entry.0.is_empty()).then_some(entry)
}

fn draw_minimap(d: &HudData) {
    if !d.minimap_present.get() || !has_ui() {
        return;
    }
    let Some(actor) = d.actor.borrow().clone() else {
        return;
    };
    let (level_name, pos, heading) = {
        let a = actor.borrow();
        (a.level.clone(), a.position, a.heading)
    };
    let f = d.minimap_frame.get();
    let cx = (f.x1 + f.x2) * 0.5;
    let cy = (f.y1 + f.y2) * 0.5;
    let radius_m = 75.0f32;
    let px_per_mx = (f.width() * 0.5) / radius_m;
    let px_per_mz = (f.height() * 0.5) / radius_m;

    let rx = (f.width() * 0.50).max(1.0);
    let ry = (f.height() * 0.50).max(1.0);
    let rounded = d.minimap_rounded.get();

    with_ui(|ui| ui.push_scissor(&f));
    let levels = d.minimap_levels.borrow();
    if let Some(l) = levels
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(&level_name))
    {
        let x1 = cx + (l.bound.x1 - pos[0]) * px_per_mx;
        let x2 = cx + (l.bound.x2 - pos[0]) * px_per_mx;
        let y1 = cy + (pos[2] - l.bound.y2) * px_per_mz;
        let y2 = cy + (pos[2] - l.bound.y1) * px_per_mz;
        let map_rect = Rect::new(x1, y1, x2, y2);
        if rounded {
            let circle_rect = Rect::new(cx - rx, cy - ry, cx + rx, cy + ry);
            with_ui(|ui| {
                let (file, texels) = match ui.textures.find(&l.texture) {
                    Some(t) => (t.file.clone(), t.scaled_rect()),
                    None => (l.texture.clone(), Rect::new(0.0, 0.0, -1.0, -1.0)),
                };
                ui.push_scissor(&circle_rect);
                ui.add_quad(DrawQuad {
                    texture: file,
                    texels,
                    screen: map_rect,
                    color: WHITE,
                    circular_clip: true,
                    ..DrawQuad::default()
                });
                ui.pop_scissor();
            });
        } else {
            hud_quad(&l.texture, map_rect, WHITE, 0.0);
        }
    }
    drop(levels);
    let spots = d.minimap_spots.borrow();
    for s in spots.iter() {
        if !s.level.eq_ignore_ascii_case(&level_name) {
            continue;
        }
        let Some((tex, size, color)) = minimap_spot_look(d, &s.kind) else {
            continue;
        };
        let sx = cx + (s.x - pos[0]) * px_per_mx;
        let sy = cy + (pos[2] - s.z) * px_per_mz;
        if rounded {
            let nx = (sx - cx) / rx;
            let ny = (sy - cy) / ry;
            if nx * nx + ny * ny > 0.94 {
                continue;
            }
        }
        hud_quad(
            &tex,
            Rect::new(
                sx - size.x * 0.5,
                sy - size.y * 0.5,
                sx + size.x * 0.5,
                sy + size.y * 0.5,
            ),
            color,
            0.0,
        );
    }
    drop(spots);
    with_ui(|ui| ui.pop_scissor());

    hud_quad(
        &d.minimap_back_tex.borrow(),
        d.minimap_back_rect.get(),
        WHITE,
        0.0,
    );
    hud_quad(
        &d.minimap_center_tex.borrow(),
        d.minimap_center_rect.get(),
        WHITE,
        0.0,
    );
    hud_quad(
        &d.minimap_compass_tex.borrow(),
        d.minimap_compass_rect.get(),
        WHITE,
        -heading,
    );
}

/// Draws the minimap, the windows, then the crosshair (`CHUDCrosshair`) while a
/// weapon is in hand and not zoomed.
pub fn hud_draw(this: &dyn Window) {
    let d = data::<HudData>(this);
    draw_minimap(d);
    window_draw(this);
    draw_crosshair(d);
}

pub fn hud_update(this: &dyn Window) {
    let d = data::<HudData>(this);
    if d.minimap_present.get() {
        if let Some(clock) = get(&d.minimap_clock) {
            let t = d.minimap_time.get();
            let hour = (t / 3_600_000) % 24;
            let minute = (t / 60_000) % 60;
            set_text_fmt(&clock, format_args!("{hour:02}:{minute:02}"));
        }
        if let Some(counter) = get(&d.minimap_counter) {
            let c = d.minimap_contacts.get();
            if c > 0 {
                set_text_fmt(&counter, format_args!("{c}"));
            } else {
                counter.set_text("");
            }
        }
    }
    let actor = d.actor.borrow().clone();
    if let Some(actor) = actor {
        let (health, power, armor) = {
            let actor = actor.borrow();
            let armor = actor
                .inventory
                .item_from_slot(OUTFIT_SLOT)
                .map_or(0.0, |it| it.borrow().condition);
            (actor.condition.health, actor.condition.power, armor)
        };
        if let Some(bar) = get(&d.health) {
            bar.set_progress_pos((health * 100.0 * 35.0).ceil() / 35.0);
        }
        if let Some(bar) = get(&d.armor) {
            bar.set_progress_pos((armor * 100.0 * 35.0).ceil() / 35.0);
        }
        if let Some(box_armor) = get(&d.soc_armor_box) {
            box_armor.show(armor > 0.0);
        }
        if let Some(bar) = get(&d.stamina) {
            bar.set_progress_pos((power * 100.0 * 35.0).ceil() / 35.0);
        }
        update_indicators(d, &actor);
        update_soc_indicators(d, &actor);
        update_boosters(d, &actor);
        update_active_item(d, &actor);
        if let Some(wb) = get(&d.soc_weapon_box) {
            let active = actor.borrow().active_item();
            let has_wpn = active.as_ref().is_some_and(|it| {
                it.borrow()
                    .info
                    .as_ref()
                    .is_some_and(|inf| matches!(inf.kind, ItemKind::Weapon | ItemKind::Grenade))
            });
            wb.show(has_wpn);
        }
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

        // Rounded CoP radar clips out the 4 square corners of the level map quad.
        actor.borrow_mut().level = "jupiter".to_string();
        d.minimap_present.set(true);
        d.minimap_rounded.set(true);
        d.minimap_frame.set(Rect::new(26.0, 26.0, 192.0, 192.0));
        d.minimap_levels.borrow_mut().push(LevelMap {
            name: "jupiter".to_string(),
            texture: "map\\map_jupiter".to_string(),
            bound: Rect::new(-400.0, -400.0, 400.0, 400.0),
            global: Rect::default(),
        });
        ctx.borrow_mut().draw.clear();
        draw_minimap(d);
        let quads = &ctx.borrow().draw.quads;
        let map_quads: Vec<_> = quads
            .iter()
            .filter(|q| q.texture == "map\\map_jupiter")
            .collect();
        assert_eq!(map_quads.len(), 1);
        assert!(
            map_quads[0].circular_clip && map_quads[0].clipped,
            "rounded CoP radar uses analytical GPU circular aperture clipping"
        );
        window_destroy(&*hud);
    }
}
