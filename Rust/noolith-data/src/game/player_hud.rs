//! The player's hands and the item in them. The port of
//! `Converter/NoolithData/src/Game/PlayerHud.cpp` (OpenXRay xrGame:
//! `player_hud`, `attachable_hud_item`, `hud_item_measures` and `CHudItem`'s
//! states).
//!
//! It has an item's hud section (its model, where the hands and the item go on
//! each screen shape, and its motions by purpose), and which motion the hands
//! play: drawing, idling with the walk, reloading, shooting or holstering. The
//! front end plays `motion()` whenever `motion_serial()` changes, and reports
//! the motion's length with `set_motion_length`. The motion ends when it runs
//! out, and the next state follows.

use crate::game::actor::Actor;
use crate::game::items::{DETECTOR_SLOT, ItemInfo};
use crate::game::weapon::WeaponFrame;
use crate::ini::{Ini, get_item};
use crate::text::{atof, strtol};
use std::collections::BTreeMap;
use std::rc::Rc;

fn read_vec3(ini: &Ini, section: &str, line: &str, out: &mut [f32; 3]) {
    let Some(text) = ini.read_string(section, line) else {
        return;
    };
    for (i, o) in out.iter_mut().enumerate() {
        *o = atof(&get_item(text, i as u32, ',')) as f32;
    }
}

/// The hands' and the item's places, for the normal screen and the wide (16:9)
/// one (`hud_item_measures::load`).
fn read_measures(ini: &Ini, section: &str, monolithic: bool) -> [HudMeasures; 2] {
    let read = |line: &str, v: &mut [f32; 3]| read_vec3(ini, section, line, v);
    let mut normal = HudMeasures::default();
    if monolithic {
        // The whole model sits in front of the camera
        // (`hud_item_measures::load_monolithic`).
        read("position", &mut normal.item_position);
        read("orientation", &mut normal.item_orientation);
        return [normal, normal];
    }
    read("hands_position", &mut normal.hands_position);
    read("hands_orientation", &mut normal.hands_orientation);
    read("item_position", &mut normal.item_position);
    read("item_orientation", &mut normal.item_orientation);
    read("aim_hud_offset_pos", &mut normal.aim_position);
    read("aim_hud_offset_rot", &mut normal.aim_rotation);
    normal.gl_position = normal.aim_position;
    normal.gl_rotation = normal.aim_rotation;
    read("gl_hud_offset_pos", &mut normal.gl_position);
    read("gl_hud_offset_rot", &mut normal.gl_rotation);
    let mut wide = normal;
    if ini.line_exist(section, "hands_position_16x9") {
        read("hands_position_16x9", &mut wide.hands_position);
        read("hands_orientation_16x9", &mut wide.hands_orientation);
    }
    if ini.line_exist(section, "aim_hud_offset_pos_16x9") {
        read("aim_hud_offset_pos_16x9", &mut wide.aim_position);
        read("aim_hud_offset_rot_16x9", &mut wide.aim_rotation);
    }
    if ini.line_exist(section, "gl_hud_offset_pos_16x9") {
        read("gl_hud_offset_pos_16x9", &mut wide.gl_position);
        read("gl_hud_offset_rot_16x9", &mut wide.gl_rotation);
    }
    [normal, wide]
}

/// The `anm_` lines' motions ("ak74_draw", a comment may follow), or, where
/// there are none (Shadow of Chernobyl), the fixed names of the model's motions
/// (`CWeapon::animGet`).
fn read_animations(
    ini: &Ini,
    section: &str,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut anims = BTreeMap::new();
    // `player_hud_motion_container::load`: the hands' motion, then the item's
    // (its `m_additional_name`) where it differs.
    let mut item_anims = BTreeMap::new();
    if let Some(section) = ini.find_section(section) {
        for item in &section.data {
            if item.has_value && item.name.starts_with("anm_") {
                anims.insert(item.name.clone(), get_item(&item.value, 0, ','));
                let item_motion = get_item(&item.value, 1, ',');
                if !item_motion.is_empty() {
                    item_anims.insert(item.name.clone(), item_motion);
                }
            }
        }
    }
    if anims.is_empty() {
        for (key, name) in [
            ("anm_show", "draw"),
            ("anm_hide", "holster"),
            ("anm_idle", "idle"),
            ("anm_reload", "reload"),
            ("anm_shots", "shoot"),
        ] {
            anims.insert(key.to_string(), name.to_string());
        }
    }
    (anims, item_anims)
}

/// Returns the model's game path as the converter names it, without an
/// extension.
fn model_path(path: &str) -> String {
    match path.rfind('.') {
        Some(dot) if !path[dot..].contains(['\\', '/']) => path[..dot].to_string(),
        _ => path.to_string(),
    }
}

/// `hud_item_measures` for one screen shape: where the hands go (from the
/// camera) and the item (from its anchor bone).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudMeasures {
    /// X-Ray metres: x right, y up and z forward.
    pub hands_position: [f32; 3],
    /// Heading, pitch and bank in degrees (`Fmatrix::setHPB`).
    pub hands_orientation: [f32; 3],
    pub item_position: [f32; 3],
    pub item_orientation: [f32; 3],
    /// Where the hands move to when aiming, to bring the sights to the eye
    /// (`aim_hud_offset_pos`, metres), and how they turn (`aim_hud_offset_rot`:
    /// radians about x, y and z).
    pub aim_position: [f32; 3],
    pub aim_rotation: [f32; 3],
    pub gl_position: [f32; 3],
    pub gl_rotation: [f32; 3],
}

/// An item's hud section (`attachable_hud_item`), such as [wpn_ak74_hud].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudItemDesc {
    pub section: String,
    /// Such as "dynamics\weapons\wpn_ak74\wpn_ak74_hud" (the model's game path,
    /// without an extension).
    pub visual: String,
    /// True for a "visual" rather than an "item_visual": Shadow of Chernobyl's
    /// models with the hands inside.
    pub monolithic: bool,
    /// Which of the hands' anchor bones carries it (`attach_place_idx`).
    pub attach_place: i32,
    /// 4:3 and 16:9. The second falls back to the first when the section has none.
    pub measures: [HudMeasures; 2],
    pub fire_bone: String,
    /// On the fire bone (X-Ray metres).
    pub fire_point: [f32; 3],
    pub fire_bone2: String,
    pub fire_point2: [f32; 3],
    pub shell_bone: String,
    /// Where shells fly out, on the shell bone.
    pub shell_point: [f32; 3],
    /// "anm_idle" to "ak74_idle" (the motion's name in the models).
    pub anims: BTreeMap<String, String>,
    /// The item's own motion where a line names one after the hands'
    /// ("anm_show_empty = pm_draw, pm_opened": "pm_opened"), by the same key.
    pub item_anims: BTreeMap<String, String>,
}

impl HudItemDesc {
    /// Returns the motion for a purpose ("anm_idle"), or `None` when the section
    /// has none.
    pub fn anim(&self, key: &str) -> Option<&str> {
        self.anims.get(key).map(String::as_str)
    }

    /// Returns the item's own motion for a purpose, when its line names one.
    pub fn item_anim(&self, key: &str) -> Option<&str> {
        self.item_anims.get(key).map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudState {
    /// Nothing in the hands, so no models are shown.
    #[default]
    Hidden,
    /// `anm_show` plays.
    Showing,
    /// `anm_idle`, `anm_idle_moving` or `anm_idle_sprint` loops.
    Idle,
    /// `anm_reload`.
    Reloading,
    /// `anm_switch_g` or `anm_switch`.
    Switching,
    /// `anm_shots`.
    Shooting,
    /// `anm_hide`, then the next item, or nothing.
    Hiding,
}

fn same(a: &Option<Rc<HudItemDesc>>, b: &Option<Rc<HudItemDesc>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// The hands and the item they hold. `set_item`, `reload` and `shoot` say what
/// happens, and `update` runs the clock.
pub struct PlayerHud {
    ini: Option<Rc<Ini>>,
    hands_visual: String,
    anchors: Vec<String>,
    described: BTreeMap<String, Rc<HudItemDesc>>,
    /// Item section to hud section ("" when none).
    hud_of_item: BTreeMap<String, String>,

    current: Option<Rc<HudItemDesc>>,
    /// What comes after the holster (`None` for nothing).
    next: Option<Rc<HudItemDesc>>,
    /// True when a `set_item` is pending behind the current motion.
    switching: bool,
    state: HudState,
    motion: String,
    /// The item's own motion with it, "" for the same one.
    item_motion: String,
    motion_serial: i32,
    motion_left: f32,
    /// Played here, and not yet started by the front end.
    motion_pending: bool,
    /// True once the actor's reload has started playing.
    reload_seen: bool,
    moving: bool,
    sprinting: bool,
    /// The rounds in the magazine of the weapon in hand (`None` for an item
    /// without one): the empty one's motions are its own.
    rounds: Option<i32>,
    gl_attached: bool,
    gl_mode: bool,
    /// How far the hands have come up to aim, 0 to 1 (`m_fZoomRotationFactor`).
    aim: f32,
    /// The way the hands lag behind the view's (`update_inertion`'s
    /// `st_last_dir`), `None` until the first frame.
    lagging: Option<[f32; 3]>,
}

/// `player_hud::update_inertion`'s defaults (`ORIGIN_OFFSET`, `TENDTO_SPEED`
/// and `PITCH_OFFSET_D`): how far the hands are moved by how far their way
/// lags the view's, how fast it catches up (a second), and how much nearer
/// they come a radian of looking up.
const INERTIA_OFFSET: f32 = -0.05;
const INERTIA_CATCH_UP: f32 = 5.0;
const PITCH_NEARER: f32 = 0.02;

impl PlayerHud {
    /// Makes the hands. Their section is "actor_hud" in the games.
    pub fn new(system_ini: Option<Rc<Ini>>, actor_hud_section: &str) -> PlayerHud {
        let mut hud = PlayerHud {
            ini: system_ini,
            hands_visual: String::new(),
            anchors: Vec::new(),
            described: BTreeMap::new(),
            hud_of_item: BTreeMap::new(),
            current: None,
            next: None,
            switching: false,
            state: HudState::Hidden,
            motion: String::new(),
            item_motion: String::new(),
            motion_serial: 0,
            motion_left: 0.0,
            motion_pending: false,
            reload_seen: false,
            moving: false,
            sprinting: false,
            aim: 0.0,
            rounds: None,
            gl_attached: false,
            gl_mode: false,
            lagging: None,
        };
        if let Some(ini) = &hud.ini {
            if let Some(visual) = ini.read_string(actor_hud_section, "visual") {
                hud.hands_visual = model_path(visual);
            }
            // ancor_0, ancor_1, ... (the misspelling is X-Ray's).
            for i in 0..8 {
                let Some(bone) = ini.read_string(actor_hud_section, &format!("ancor_{i}")) else {
                    break;
                };
                hud.anchors.push(bone.to_string());
            }
        }
        hud
    }

    /// Returns [actor_hud]'s `visual`: the hands model
    /// ("dynamics\weapons\wpn_hand\wpn_hand_01"), or "" when the game has none.
    pub fn hands_visual(&self) -> &str {
        &self.hands_visual
    }

    /// Returns ancor_0 and ancor_1: the hands' bones that items attach to.
    pub fn anchors(&self) -> &[String] {
        &self.anchors
    }

    /// Returns an item's hud section (its "hud" line) described, read once, or
    /// `None` when it has none.
    pub fn describe_item(&mut self, item_section: &str) -> Option<Rc<HudItemDesc>> {
        let ini = self.ini.clone()?;
        let hud = match self.hud_of_item.get(item_section) {
            Some(hud) => hud.clone(),
            None => {
                let hud = ini
                    .read_string(item_section, "hud")
                    .unwrap_or("")
                    .to_string();
                self.hud_of_item
                    .insert(item_section.to_string(), hud.clone());
                hud
            }
        };
        if hud.is_empty() {
            None
        } else {
            self.describe(&hud)
        }
    }

    pub fn describe(&mut self, hud_section: &str) -> Option<Rc<HudItemDesc>> {
        let ini = self.ini.clone()?;
        if !ini.section_exist(hud_section) {
            return None;
        }
        if let Some(known) = self.described.get(hud_section) {
            return Some(known.clone());
        }

        let mut d = HudItemDesc {
            section: hud_section.to_string(),
            ..HudItemDesc::default()
        };
        if let Some(visual) = ini.read_string(hud_section, "item_visual") {
            d.visual = model_path(visual);
        } else if let Some(whole) = ini.read_string(hud_section, "visual") {
            d.visual = model_path(whole);
            d.monolithic = true;
        }
        if let Some(place) = ini.read_string(hud_section, "attach_place_idx") {
            d.attach_place = strtol(place).0;
        }

        d.measures = read_measures(&ini, hud_section, d.monolithic);
        if let Some(bone) = ini.read_string(hud_section, "fire_bone") {
            d.fire_bone = bone.to_string();
            read_vec3(&ini, hud_section, "fire_point", &mut d.fire_point);
        }
        d.fire_bone2 = ini
            .read_string(hud_section, "fire_bone2")
            .map_or_else(|| d.fire_bone.clone(), str::to_string);
        d.fire_point2 = d.fire_point;
        read_vec3(&ini, hud_section, "fire_point2", &mut d.fire_point2);
        if let Some(bone) = ini.read_string(hud_section, "shell_bone") {
            d.shell_bone = bone.to_string();
            read_vec3(&ini, hud_section, "shell_point", &mut d.shell_point);
        }

        (d.anims, d.item_anims) = read_animations(&ini, hud_section);
        let d = Rc::new(d);
        self.described.insert(hud_section.to_string(), d.clone());
        Some(d)
    }

    /// Takes an item in hand (`None` for empty hands): the one there holsters
    /// first, then the new one is drawn.
    pub fn set_item(&mut self, item: Option<&ItemInfo>) {
        let target = item.and_then(|item| self.describe_item(&item.section));
        if self.state == HudState::Hidden {
            if target.is_some() {
                self.current = target;
                self.play(HudState::Showing, "anm_show", None);
            }
            return;
        }
        if same(&target, &self.current) && !self.switching {
            return;
        }
        if same(&target, &self.current) && self.switching && self.state != HudState::Hiding {
            // Changed back before the holster began, so there is nothing to do after all.
            self.switching = false;
            self.next = None;
            return;
        }
        self.next = target;
        self.switching = true;
        if self.state == HudState::Idle {
            self.play(HudState::Hiding, "anm_hide", None);
        }
    }

    fn has(&self, key: &str) -> bool {
        let Some(current) = &self.current else {
            return false;
        };
        if self.gl_mode && current.anim(&format!("{key}_g")).is_some() {
            return true;
        }
        if self.gl_attached && !self.gl_mode && current.anim(&format!("{key}_w_gl")).is_some() {
            return true;
        }
        current.anim(key).is_some()
    }

    /// Plays the reload when idle.
    pub fn reload(&mut self) {
        if self.state == HudState::Idle && self.has("anm_reload") {
            self.play(HudState::Reloading, "anm_reload", None);
        }
    }

    /// Plays the shot (for a knife, its swing, the second attack's when `second`)
    /// when idle or shooting.
    pub fn shoot(&mut self, second: bool) {
        if (self.state != HudState::Idle && self.state != HudState::Shooting)
            || self.current.is_none()
        {
            return;
        }
        // Firearms play `anm_shots` each shot. The knife swings: `anm_attack` and
        // `anm_attack2` (`CWeaponKnife::switch2_Attacking`).
        if self.has("anm_shots") {
            // `CWeaponPistol::PlayAnimShoot`: the last round's shot leaves the
            // slide back.
            let last = self.rounds == Some(0) && self.has("anm_shot_l");
            let key = if last { "anm_shot_l" } else { "anm_shots" };
            self.play(HudState::Shooting, key, None);
        } else if second && self.has("anm_attack2") {
            self.play(HudState::Shooting, "anm_attack2", None);
        } else if self.has("anm_attack") {
            self.play(HudState::Shooting, "anm_attack", None);
        } else if self.has("anm_throw") {
            self.play(HudState::Shooting, "anm_throw", None);
        }
    }

    /// Returns true while the hands can use the item (not drawing, holstering or
    /// reloading).
    pub fn ready(&self) -> bool {
        self.state == HudState::Idle || self.state == HudState::Shooting
    }

    /// The hands follow the actor for a frame (before `update`): the active slot's
    /// item is drawn (a change holsters first), a shot or a swing plays for each
    /// one the weapon made, the reload plays when the actor starts one, and the
    /// actor's reload finishes when the hands are done with it.
    pub fn follow(&mut self, actor: &mut Actor, frame: &WeaponFrame) {
        let rounds = |actor: &Actor| {
            let knife = actor.weapon.params().is_some_and(|p| p.knife);
            actor
                .active_item()
                .filter(|item| {
                    !knife && item.borrow().info.as_ref().is_some_and(|i| i.mag_size > 0)
                })
                .map(|item| item.borrow().ammo)
        };
        let (gl_attached, gl_mode) = actor
            .active_item()
            .and_then(|item| {
                let i = item.borrow();
                let p = actor.weapon.params()?;
                let attached = p.has_grenade_launcher(i.addons);
                Some((attached, attached && i.gl_mode))
            })
            .unwrap_or((false, false));
        let prev_gl = (self.gl_attached, self.gl_mode);
        self.gl_attached = gl_attached;
        self.gl_mode = gl_mode;
        self.rounds = rounds(actor);
        let info = actor
            .active_item()
            .or_else(|| {
                actor
                    .detector_active
                    .then(|| actor.inventory.item_from_slot(DETECTOR_SLOT))
                    .flatten()
            })
            .and_then(|item| item.borrow().info.clone());
        self.set_item(info.as_deref());
        if frame.switched_gl {
            let sw_key = if self.gl_mode {
                "anm_switch_g"
            } else {
                "anm_switch"
            };
            if self
                .current
                .as_ref()
                .is_some_and(|c| c.anim(sw_key).is_some())
            {
                self.play(HudState::Switching, sw_key, None);
            } else if self.state == HudState::Idle {
                self.play_idle();
            }
        } else if frame.swing {
            self.shoot(frame.swing_second);
        } else if (frame.shot_count > 0 || frame.gl_shot_count > 0)
            && !actor.weapon.params().is_some_and(|p| p.knife)
        {
            self.shoot(false);
        } else if self.state == HudState::Idle && prev_gl != (self.gl_attached, self.gl_mode) {
            self.play_idle();
        }
        if actor.reloading() {
            if self.state == HudState::Reloading {
                self.reload_seen = true;
            } else if self.reload_seen || !self.visible() || !self.has("anm_reload") {
                // The hands are done (or have nothing to play), so the magazine is in.
                actor.finish_reload();
                self.reload_seen = false;
            } else if self.state == HudState::Idle {
                self.reload();
            }
        } else {
            self.reload_seen = false;
        }
        // A finished reload has filled the magazine: the motions after it
        // are the loaded weapon's. The idle may have begun a frame before it
        // went in (X-Ray loads it first), so it starts again.
        let was_empty = self.rounds == Some(0);
        self.rounds = rounds(actor);
        if self.state == HudState::Idle && was_empty != (self.rounds == Some(0)) {
            self.play_idle();
        }
    }

    /// Runs a frame: the current motion's time runs out, and the idle follows the
    /// player's movement.
    pub fn update(&mut self, seconds: f32, moving: bool, sprinting: bool) {
        if self.state == HudState::Hidden {
            return;
        }
        let movement_changed = moving != self.moving || sprinting != self.sprinting;
        self.moving = moving;
        self.sprinting = sprinting;
        if self.state == HudState::Idle {
            if movement_changed {
                self.play_idle();
            }
            return;
        }
        if self.motion_pending {
            // The front end hasn't started the motion yet, so it doesn't run down before it
            // plays.
            return;
        }
        self.motion_left -= seconds;
        if self.motion_left <= 0.0 {
            self.advance();
        }
    }

    /// `CWeapon::UpdateHudAdditonal`'s clock: the hands come up to aim over the
    /// weapon's `zoom_rotate_time` while it is zoomed, and go back as fast. With
    /// nothing in the hands they are down.
    pub fn update_aim(&mut self, seconds: f32, aiming: bool, rotate_time: f32) {
        if self.state == HudState::Hidden {
            self.aim = 0.0;
            return;
        }
        let step = if rotate_time > 0.0 {
            seconds / rotate_time
        } else {
            1.0
        };
        self.aim = if aiming {
            (self.aim + step).min(1.0)
        } else {
            (self.aim - step).max(0.0)
        };
    }

    /// Returns how far the hands have come up to aim, from 0 to 1.
    pub fn aim(&self) -> f32 {
        self.aim
    }

    /// `player_hud::update_inertion`: the hands sway as the view turns. Their
    /// way lags behind the view's (`view`, a unit vector, X-Ray's space) and
    /// catches up over a fifth of a second, and they're moved by how far it
    /// lags, against the turn; looking up brings them nearer, looking down
    /// takes them further. Returns the move for this frame, in X-Ray's space.
    ///
    /// The lag starts at the view's way (X-Ray's starts at nothing, and the
    /// hands come in from behind on the first frames).
    pub fn sway(&mut self, view: [f32; 3], seconds: f32) -> [f32; 3] {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let mut last = self.lagging.unwrap_or(view);
        let mut behind = sub(view, last);
        // Never more than a right angle behind.
        let length = dot(last, last).sqrt();
        let last_way = if length > 1e-7 {
            last.map(|v| v / length)
        } else {
            [0.0; 3]
        };
        if dot(last_way, view) < 1e-7 {
            let across = cross(last, view);
            last = cross(view, across);
            behind = sub(view, last);
        }
        let catch_up = INERTIA_CATCH_UP * seconds;
        self.lagging = Some([0, 1, 2].map(|i| last[i] + behind[i] * catch_up));
        // `getP`: up is positive.
        let pitch = view[1].clamp(-1.0, 1.0).asin();
        [0, 1, 2].map(|i| behind[i] * INERTIA_OFFSET - view[i] * pitch * PITCH_NEARER)
    }

    /// Returns how the hands are moved and turned now to aim, for the screen's
    /// shape: the item's aim offsets by how far they've come up (metres, and
    /// radians about x, y and z).
    pub fn aim_offset(&self, wide_screen: bool) -> ([f32; 3], [f32; 3]) {
        let measures = self.measures(wide_screen);
        let (pos, rot) = if self.gl_mode {
            (measures.gl_position, measures.gl_rotation)
        } else {
            (measures.aim_position, measures.aim_rotation)
        };
        (pos.map(|v| v * self.aim), rot.map(|v| v * self.aim))
    }

    /// The front end played `motion()`: how long it runs, in seconds (0 when it has
    /// no such motion: it's over at once).
    pub fn set_motion_length(&mut self, seconds: f32) {
        self.motion_left = if seconds > 0.0 { seconds } else { 0.0 };
        self.motion_pending = false;
    }

    /// Returns the item being shown (`None` while hidden).
    pub fn current(&self) -> Option<&Rc<HudItemDesc>> {
        self.current.as_ref()
    }

    pub fn state(&self) -> HudState {
        self.state
    }

    pub fn visible(&self) -> bool {
        self.state != HudState::Hidden
    }

    /// Returns the motion playing (a name in the models).
    pub fn motion(&self) -> &str {
        &self.motion
    }

    /// Returns the item's own motion to play with `motion()`, when its hud line
    /// names one ("" for none: it plays the hands' motion if it has it, or its
    /// idle).
    pub fn item_motion(&self) -> &str {
        &self.item_motion
    }

    /// Returns a serial that changes with each new motion.
    pub fn motion_serial(&self) -> i32 {
        self.motion_serial
    }

    pub fn motion_loops(&self) -> bool {
        self.state == HudState::Idle
    }

    /// Returns the current item's measures for the screen's shape.
    pub fn measures(&self, wide_screen: bool) -> HudMeasures {
        self.current
            .as_ref()
            .map_or_else(HudMeasures::default, |current| {
                current.measures[usize::from(wide_screen)]
            })
    }

    /// Returns the names a motion may have in a model: the name, then its numbered
    /// variants (name0..name7), as X-Ray looks them up.
    pub fn motion_variants(name: &str) -> Vec<String> {
        let mut names = vec![name.to_string()];
        for i in 0..8 {
            names.push(format!("{name}{i}"));
        }
        names
    }

    fn advance(&mut self) {
        match self.state {
            HudState::Showing | HudState::Reloading | HudState::Switching | HudState::Shooting => {
                if self.switching {
                    self.play(HudState::Hiding, "anm_hide", None);
                } else {
                    self.play_idle();
                }
            }
            HudState::Hiding => {
                self.current = self.next.take();
                self.switching = false;
                if self.current.is_some() {
                    self.play(HudState::Showing, "anm_show", None);
                } else {
                    self.state = HudState::Hidden;
                    self.motion.clear();
                    self.motion_serial = self.motion_serial.wrapping_add(1);
                }
            }
            _ => {}
        }
    }

    fn play(&mut self, next_state: HudState, key: &str, fallback_key: Option<&str>) {
        self.state = next_state;
        // `CWeaponPistol`'s motions with the magazine empty: the line's
        // "_empty" one, where the section has it; rifles with grenade
        // launchers use "_g" (in GL mode) and "_w_gl" (GL attached).
        let empty = !self.gl_mode && self.rounds == Some(0);
        let (gl_mode, gl_attached) = (self.gl_mode, self.gl_attached);
        let chosen = self.current.as_ref().and_then(|current| {
            [Some(key), fallback_key, Some("anm_idle")]
                .into_iter()
                .flatten()
                .find_map(|base| {
                    let mut candidates: Vec<String> = Vec::with_capacity(3);
                    if gl_mode && !base.ends_with("_g") {
                        candidates.push(format!("{base}_g"));
                    } else if gl_attached && !gl_mode && !base.contains("_w_gl") {
                        if let Some(rest) = base.strip_prefix("anm_idle_") {
                            candidates.push(format!("anm_idle_w_gl_{rest}"));
                        }
                        candidates.push(format!("{base}_w_gl"));
                    }
                    if empty {
                        candidates.push(format!("{base}_empty"));
                    }
                    candidates.push(base.to_string());
                    candidates
                        .into_iter()
                        .find_map(|cand| current.anim(&cand).map(|name| (current, cand, name)))
                })
        });
        (self.motion, self.item_motion) = match chosen {
            Some((current, key, name)) => (
                name.to_string(),
                current.item_anim(&key).unwrap_or("").to_string(),
            ),
            None => (String::new(), String::new()),
        };
        self.motion_serial = self.motion_serial.wrapping_add(1);
        self.motion_left = 0.0;
        self.motion_pending = true;
    }

    fn play_idle(&mut self) {
        let key = if self.sprinting {
            "anm_idle_sprint"
        } else if self.moving {
            "anm_idle_moving"
        } else {
            "anm_idle"
        };
        self.play(HudState::Idle, key, Some("anm_idle"));
        self.motion_pending = false; // an idle loops: no clock
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::items::ItemCatalogue;
    use crate::ini::NoFiles;

    #[test]
    fn the_hands_come_up_to_aim() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[actor_hud]\nvisual = hands\nancor_0 = lead_gun\n",
                "[wpn_pm]\nclass = WP_PM\nhud = wpn_pm_hud\nslot = 1\ninv_grid_x = 0\n",
                "[wpn_pm_hud]\nitem_visual = pm_hud\nhands_position = 0,0,0\n",
                "anm_show = pm_draw, pm_opened ;the slide back\nanm_idle = pm_idle\n",
                "aim_hud_offset_pos = -0.1,0.04,0\naim_hud_offset_rot = 0,0.01,-0.03\n",
                "aim_hud_offset_pos_16x9 = -0.16,0.08,0\naim_hud_offset_rot_16x9 = 0.03,0.05,-0.02\n",
            ),
            "",
            &NoFiles,
        ));
        let catalogue = ItemCatalogue::new(Some(ini.clone()));
        let mut hud = PlayerHud::new(Some(ini), "actor_hud");
        // Nothing in the hands: they don't come up.
        hud.update_aim(1.0, true, 0.25);
        assert_eq!(hud.aim(), 0.0);
        hud.set_item(catalogue.get("wpn_pm").as_deref());
        assert_eq!(hud.aim_offset(true), ([0.0; 3], [0.0; 3]));
        // Taken out: the hands' motion and the pistol's own.
        assert_eq!((hud.motion(), hud.item_motion()), ("pm_draw", "pm_opened"));
        hud.set_motion_length(0.0);
        hud.update(0.1, false, false);
        assert_eq!((hud.motion(), hud.item_motion()), ("pm_idle", ""));
        // A quarter second to come up: half way after half of it.
        hud.update_aim(0.125, true, 0.25);
        assert!((hud.aim() - 0.5).abs() < 1e-6);
        let (position, rotation) = hud.aim_offset(true);
        assert!((position[0] + 0.08).abs() < 1e-6 && (rotation[1] - 0.025).abs() < 1e-6);
        hud.update_aim(1.0, true, 0.25);
        assert_eq!(hud.aim(), 1.0);
        // The measures of the screen's shape.
        assert_eq!(hud.aim_offset(true).0, [-0.16, 0.08, 0.0]);
        assert_eq!(hud.aim_offset(false).0, [-0.1, 0.04, 0.0]);
        assert_eq!(hud.aim_offset(false).1, [0.0, 0.01, -0.03]);
        // And down again as fast.
        hud.update_aim(0.1, false, 0.25);
        assert!((hud.aim() - 0.6).abs() < 1e-6);
        hud.update_aim(1.0, false, 0.25);
        assert_eq!(hud.aim(), 0.0);
    }

    #[test]
    fn the_hands_sway_behind_the_view() {
        let mut hud = PlayerHud::new(None, "actor_hud");
        let ahead = [0.0, 0.0, 1.0];
        // Looking the same way: they stay.
        assert_eq!(hud.sway(ahead, 0.02), [0.0; 3]);
        assert_eq!(hud.sway(ahead, 0.02), [0.0; 3]);
        // Turned to the right (x): their way lags to the left, and they're
        // moved left, a twentieth of how far it lags.
        let right = [0.6, 0.0, 0.8];
        let first = hud.sway(right, 0.02);
        assert!((first[0] + 0.03).abs() < 1e-6, "{first:?}");
        assert!(first[0] < 0.0 && (first[2] - 0.01).abs() < 1e-6);
        // They catch up: a tenth of the lag goes each fiftieth of a second.
        let second = hud.sway(right, 0.02);
        assert!((second[0] - first[0] * 0.9).abs() < 1e-6, "{second:?}");
        for _ in 0..100 {
            hud.sway(right, 0.02);
        }
        assert!(hud.sway(right, 0.02)[0].abs() < 1e-5);
        // Looking 30 degrees up, settled: they're 1 cm nearer along the view.
        let up = [0.0, 0.5, 0.75f32.sqrt()];
        for _ in 0..200 {
            hud.sway(up, 0.02);
        }
        let near = hud.sway(up, 0.02);
        let along = near[1] * up[1] + near[2] * up[2];
        assert!(
            (along + 0.02 * std::f32::consts::FRAC_PI_6).abs() < 1e-4,
            "{near:?}"
        );
        // Turned right round in a frame: no more than a right angle behind.
        let back = [0.0, 0.0, -1.0];
        let mut hud = PlayerHud::new(None, "actor_hud");
        hud.sway(ahead, 0.02);
        let swung = hud.sway(back, 0.02);
        assert!(
            swung.iter().all(|v| v.abs() <= 0.05 * 2f32.sqrt() + 1e-5),
            "{swung:?}"
        );
    }

    /// The C++ `TestPlayerHud`.
    #[test]
    fn player_hud() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[actor_hud]\nvisual = dynamics\\weapons\\wpn_hand\\wpn_hand_01\nancor_0 = lead_gun ;r_hand\nancor_1 = l_hand\n",
                "[wpn_ak74]\nclass = WP_AK74\nhud = wpn_ak74_hud\nslot = 2\ninv_grid_x = 0\n",
                "[wpn_ak74_hud]\nattach_place_idx = 0\nitem_visual = dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud.ogf\n",
                "hands_position = -0.12,-0.18,0.13\nhands_orientation = -2.6,0,-2.55\nhands_position_16x9 = -0.1195,-0.199,0.091\nhands_orientation_16x9 = -0.75,1.7,-4.2\n",
                "item_position = 0.004,0.0085,-0.0059\nitem_orientation = -15.5,-3.3,367.2\nfire_point = 0,0.042,0.684\nfire_bone = wpn_body\n",
                "anm_show = ak74_draw\nanm_hide = ak74_holster\nanm_idle = ak74_idle\nanm_idle_sprint = ak74_idle_sprint\nanm_idle_moving = ak74_idle_moving\n",
                "anm_shots = ak74_shoot\nanm_reload = ak74_reload ;a comment\n",
                "[wpn_knife]\nclass = WP_KNIFE\nhud = wpn_knife_hud\nslot = 0\ninv_grid_x = 0\n",
                "[wpn_knife_hud]\nvisual = dynamics\\weapons\\wpn_knife\\wpn_knife_hud.ogf\nposition = 0,0,0\norientation = 0,0,0\n",
                "[medkit]\nclass = S_FOOD\ninv_grid_x = 0\n",
            ),
            "",
            &NoFiles,
        ));
        let catalogue = ItemCatalogue::new(Some(ini.clone()));
        let mut hud = PlayerHud::new(Some(ini), "actor_hud");
        assert!(
            hud.hands_visual() == "dynamics\\weapons\\wpn_hand\\wpn_hand_01"
                && hud.anchors().len() == 2
                && hud.anchors()[0] == "lead_gun",
            "the hands and their anchors"
        );
        let ak = hud.describe_item("wpn_ak74").expect("the rifle's hud");
        assert!(
            ak.visual == "dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud"
                && !ak.monolithic
                && ak.attach_place == 0,
            "the rifle's hud section and model"
        );
        assert!(
            ak.measures[0].hands_position[0] == -0.12
                && ak.measures[1].hands_orientation[1] == 1.7
                && ak.measures[1].item_orientation[2] == 367.2,
            "measures for both screen shapes"
        );
        assert!(
            ak.fire_bone == "wpn_body" && ak.fire_point[2] == 0.684,
            "the fire point"
        );
        assert!(
            ak.anim("anm_reload") == Some("ak74_reload") && ak.anim("anm_bore").is_none(),
            "motions by purpose, comments dropped"
        );
        let knife = hud.describe_item("wpn_knife").expect("the knife's hud");
        assert!(
            knife.monolithic && knife.anim("anm_show") == Some("draw"),
            "a model with the hands inside, Shadow of Chernobyl's motion names"
        );
        assert!(
            hud.describe_item("medkit").is_none() && hud.describe("nothing").is_none(),
            "items without a hud"
        );

        // Drawing, idling with the walk, reloading, switching and holstering.
        assert!(
            hud.state() == HudState::Hidden && !hud.visible() && hud.motion().is_empty(),
            "starts hidden"
        );
        let mut serial = hud.motion_serial();
        hud.set_item(catalogue.get("wpn_ak74").as_deref());
        assert!(
            hud.state() == HudState::Showing
                && hud.motion() == "ak74_draw"
                && hud.motion_serial() != serial
                && hud.current().is_some_and(|c| Rc::ptr_eq(c, &ak)),
            "taking the rifle draws it"
        );
        serial = hud.motion_serial();
        hud.update(5.0, false, false);
        assert!(
            hud.state() == HudState::Showing && hud.motion_serial() == serial,
            "the draw waits until the front end plays it"
        );
        hud.set_motion_length(1.0);
        hud.update(0.5, false, false);
        assert!(
            hud.state() == HudState::Showing,
            "half way through the draw"
        );
        hud.update(0.6, false, false);
        assert!(
            hud.state() == HudState::Idle && hud.motion() == "ak74_idle" && hud.motion_loops(),
            "then idle"
        );
        hud.update(0.1, true, false);
        assert_eq!(hud.motion(), "ak74_idle_moving", "walking idle");
        hud.update(0.1, true, true);
        assert_eq!(hud.motion(), "ak74_idle_sprint", "sprinting idle");
        serial = hud.motion_serial();
        hud.update(10.0, true, true);
        assert_eq!(hud.motion_serial(), serial, "an idle loops without a clock");
        hud.reload();
        assert!(
            hud.state() == HudState::Reloading && hud.motion() == "ak74_reload",
            "reloading"
        );
        hud.set_motion_length(2.0);
        hud.update(2.5, false, false);
        assert!(
            hud.state() == HudState::Idle && hud.motion() == "ak74_idle",
            "idle after the reload"
        );
        hud.shoot(false);
        assert!(
            hud.state() == HudState::Shooting && hud.motion() == "ak74_shoot",
            "a shot"
        );
        hud.set_motion_length(0.1);
        hud.set_item(catalogue.get("wpn_knife").as_deref());
        assert!(
            hud.state() == HudState::Shooting,
            "the switch waits for the shot"
        );
        hud.update(0.2, false, false);
        assert!(
            hud.state() == HudState::Hiding && hud.motion() == "ak74_holster",
            "then the rifle holsters"
        );
        hud.set_motion_length(1.0);
        hud.update(1.1, false, false);
        assert!(
            hud.state() == HudState::Showing
                && hud.current().is_some_and(|c| Rc::ptr_eq(c, &knife))
                && hud.motion() == "draw",
            "and the knife comes out"
        );
        hud.set_motion_length(0.5);
        hud.update(0.6, false, false);
        hud.set_item(None);
        assert!(
            hud.state() == HudState::Hiding && hud.motion() == "holster",
            "empty hands holster the knife"
        );
        hud.set_motion_length(0.5);
        hud.update(0.6, false, false);
        assert!(
            hud.state() == HudState::Hidden && hud.current().is_none() && hud.motion().is_empty(),
            "hidden again"
        );
        hud.set_item(catalogue.get("medkit").as_deref());
        assert!(
            hud.state() == HudState::Hidden,
            "an item without a hud shows nothing"
        );
        let variants = PlayerHud::motion_variants("ak74_shoot");
        assert!(
            variants.len() == 9
                && variants[0] == "ak74_shoot"
                && variants[1] == "ak74_shoot0"
                && variants[8] == "ak74_shoot7",
            "a motion's numbered variants"
        );
    }

    /// The hands' part of the C++ `TestCombat`: draw, then the reload plays, and
    /// the magazine goes in when it's done.
    #[test]
    fn the_hands_follow_the_actor() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n",
                "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\n",
                "[wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = wpn_ak_hud\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nammo_class = ammo_545\n",
                "[wpn_ak_hud]\nitem_visual = dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud\nanm_show = ak_draw\nanm_idle = ak_idle\nanm_reload = ak_reload\nanm_shots = ak_shoot\n",
            ),
            "",
            &NoFiles,
        ));
        let catalogue = Rc::new(ItemCatalogue::new(Some(ini.clone())));
        let mut gunner = Actor::default();
        gunner.new_game(&catalogue, None);
        let gun = gunner.inventory.add("wpn_ak", true).expect("a rifle");
        gunner.inventory.add_ammo("ammo_545", 60);
        gun.borrow_mut().ammo = 5;
        let slot = gun.borrow().slot;
        gunner.select_slot(slot);
        let mut hands = PlayerHud::new(Some(ini), "actor_hud");
        let none = WeaponFrame::default();
        hands.follow(&mut gunner, &none);
        assert!(
            hands.state() == HudState::Showing && hands.motion() == "ak_draw" && !hands.ready(),
            "the rifle is drawn"
        );
        hands.set_motion_length(0.5);
        hands.update(0.6, false, false);
        assert!(
            gunner.start_reload() && hands.ready(),
            "ready, the reload starts"
        );
        hands.follow(&mut gunner, &none);
        assert!(
            hands.state() == HudState::Reloading
                && hands.motion() == "ak_reload"
                && gun.borrow().ammo == 5,
            "the reload plays, the magazine not in yet"
        );
        hands.set_motion_length(2.0);
        hands.update(1.0, false, false);
        hands.follow(&mut gunner, &none);
        assert!(gunner.reloading() && gun.borrow().ammo == 5, "half way");
        hands.update(1.5, false, false);
        hands.follow(&mut gunner, &none);
        assert!(
            !gunner.reloading() && gun.borrow().ammo == 30 && hands.state() == HudState::Idle,
            "done, loaded"
        );
        let shot_frame = WeaponFrame {
            shot_count: 1,
            ..WeaponFrame::default()
        };
        hands.follow(&mut gunner, &shot_frame);
        assert!(
            hands.state() == HudState::Shooting && hands.motion() == "ak_shoot",
            "a shot plays anm_shots"
        );
    }

    #[test]
    fn an_empty_pistols_motions_are_its_own() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n",
                "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 50\n",
                "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 0\nslot = 1\nhud = wpn_pm_hud\nrpm = 300\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\n",
                "[wpn_pm_hud]\nitem_visual = pm_hud\nanm_show = pm_draw\nanm_show_empty = pm_draw, pm_opened\n",
                "anm_idle = pm_idle\nanm_idle_empty = pm_idle, pm_opened\nanm_shots = pm_shoot\nanm_shot_l = pm_shoot, pm_open\n",
                "anm_reload = pm_reload\nanm_reload_empty = pm_reload, pm_close\n",
            ),
            "",
            &NoFiles,
        ));
        let catalogue = Rc::new(ItemCatalogue::new(Some(ini.clone())));
        let mut gunner = Actor::default();
        gunner.new_game(&catalogue, None);
        let gun = gunner.inventory.add("wpn_pm", true).expect("a pistol");
        gunner.inventory.add_ammo("ammo_9x18", 20);
        gun.borrow_mut().ammo = 1;
        let slot = gun.borrow().slot;
        gunner.select_slot(slot);
        let mut hands = PlayerHud::new(Some(ini), "actor_hud");
        let none = WeaponFrame::default();
        let shot = WeaponFrame {
            shot_count: 1,
            ..WeaponFrame::default()
        };
        let done = |hands: &mut PlayerHud, gunner: &mut Actor, frame: &WeaponFrame| {
            hands.follow(gunner, frame);
            hands.set_motion_length(0.1);
            hands.update(0.2, false, false);
            (hands.motion().to_string(), hands.item_motion().to_string())
        };
        // A round in it: drawn as ever.
        hands.follow(&mut gunner, &none);
        assert_eq!((hands.motion(), hands.item_motion()), ("pm_draw", ""));
        assert_eq!(done(&mut hands, &mut gunner, &none).0, "pm_idle");
        // The last round: its shot leaves the slide back, and so does the idle.
        gun.borrow_mut().ammo = 0;
        hands.follow(&mut gunner, &shot);
        assert_eq!(
            (hands.motion(), hands.item_motion()),
            ("pm_shoot", "pm_open")
        );
        assert_eq!(
            done(&mut hands, &mut gunner, &none),
            ("pm_idle".to_string(), "pm_opened".to_string())
        );
        // The reload of an empty pistol closes it, and once loaded the idle is
        // the loaded one's.
        assert!(gunner.start_reload());
        hands.follow(&mut gunner, &none);
        assert_eq!(
            (hands.motion(), hands.item_motion()),
            ("pm_reload", "pm_close")
        );
        hands.set_motion_length(0.2);
        hands.update(0.1, false, false);
        hands.follow(&mut gunner, &none);
        hands.update(0.2, false, false);
        hands.follow(&mut gunner, &none);
        assert!(gun.borrow().ammo == 8 && hands.state() == HudState::Idle);
        assert_eq!((hands.motion(), hands.item_motion()), ("pm_idle", ""));
    }
}
