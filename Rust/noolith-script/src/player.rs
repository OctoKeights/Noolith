//! The player's game around the script engine: the port of what Unreal's
//! `NoolithScriptEngine.cpp` (`FNoolithScriptEngine` and its
//! `FPersistentGame`, on the `unreal-last` branch) did in plain C++.
//!
//! The actor, the item catalogue, the hands, the items lying in the levels and
//! the ballistics outlive the script engine, which starts over with every level
//! built, so they are a [`PlayerGame`] of their own that each level's engine is
//! attached to. Here too are the actor's frame, the weapon's frame with its
//! sounds, hits, the player's status, picking things up, the use key and its
//! tip, and the UI's input sent to the main menu or to the game's dialogs.
//!
//! Positions and directions are X-Ray's (metres, left-handed, Y up), speeds are
//! m/s and angles radians. The front end converts them.

use crate::engine::Core;
use crate::server_objects::Kind;
use noolith_data::game::actor::{Actor, ActorCondition, Item, Motion, ThrownItem};
use noolith_data::game::combat::{Difficulty, Hit};
use noolith_data::game::detector::{
    ArtefactVisibility, DetectedArtefact, Detector, DetectorFrame, DetectorParams,
    read_artefact_detection,
};
use noolith_data::game::items::{DETECTOR_SLOT, ItemCatalogue, ItemKind};
use noolith_data::game::player_hud::{HudState, PlayerHud};
use noolith_data::game::weapon::{BallisticsConfig, ShooterState, Shot, WeaponParams};
use noolith_data::game::world::{World, WorldItem};
use noolith_data::ini::{DiskFiles, Ini, IniFiles};
use noolith_data::ui::core::FileSystem;
use noolith_data::ui::hud::HudExt;
use noolith_data::ui::input::KeyBindings;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

pub type ActorRef = Rc<RefCell<Actor>>;

/// The player of the game being played (`FPersistentGame`).
pub struct PlayerGame {
    data_dir: String,
    /// <data>/configs, or <data>/config where that is what the data has (as the
    /// engine's).
    config_dir: String,
    system_ini: Rc<Ini>,
    catalogue: Rc<ItemCatalogue>,
    actor: RefCell<Option<ActorRef>>,
    /// The hands, and the item in them.
    hud: RefCell<PlayerHud>,
    ballistics: BallisticsConfig,
    difficulty: Cell<Difficulty>,
    /// The seconds the weapon has been updated (aim bullets).
    weapon_time: Cell<f32>,
    last_moving: Cell<bool>,
    last_sprinting: Cell<bool>,
    last_hud_state: Cell<HudState>,
    /// alife.ltx's `time_factor`: game seconds a real second.
    time_factor: f32,
    /// World items thrown out of the inventory, for the front end to place.
    dropped: RefCell<Vec<u32>>,
    /// The items lying in the levels.
    world: RefCell<World>,
    /// The use key since the last look.
    use_requested: Cell<bool>,
    pickup_candidate: Cell<u32>,
    /// The engine's game UI the drop and use callbacks are on, to know when to set
    /// them again.
    attached_to: RefCell<Weak<noolith_data::ui::game::GameUi>>,
    /// configs/default_controls.ltx's keys, for the weapon's keys while no script
    /// engine with the player's own bindings runs.
    default_keys: KeyBindings,
    detector: RefCell<Option<(String, Detector)>>,
    artefact_vis: RefCell<BTreeMap<u32, ArtefactVisibility>>,
    detector_frame: RefCell<DetectorFrame>,
    alife_world_items: RefCell<BTreeMap<u16, u32>>,
    hidden_world_items: RefCell<BTreeSet<u32>>,
}

/// How the player moves this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct ActorMotion {
    pub moving: bool,
    pub running: bool,
    pub sprinting: bool,
    pub jumped: bool,
}

/// The shooter as the weapon's dispersion sees it, in X-Ray's units.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShooterMotion {
    /// In m/s.
    pub velocity: f32,
    /// In rad/s.
    pub angular_velocity: f32,
    pub crouch: bool,
    pub accelerated: bool,
}

/// A sound the weapon makes this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponSoundPlay {
    pub file: String,
    pub volume: f32,
    pub delay: f32,
}

/// What the weapon did this frame (`FNoolithWeaponFrame`), for the front end to
/// show and play.
#[derive(Clone, Debug, Default)]
pub struct WeaponFrameOut {
    pub sounds: Vec<WeaponSoundPlay>,
    pub shots: Vec<Shot>,
    pub launched_grenades: Vec<noolith_data::game::weapon::LaunchedGrenade>,
    /// True when a shot was fired (not a knife's blow): the flash, smoke and shell
    /// below.
    pub shot: bool,
    pub gl_shot: bool,
    pub flame_particles: String,
    pub smoke_particles: String,
    pub shell_particles: String,
    pub light: bool,
    pub light_color: [f32; 3],
    pub light_range: f32,
    pub light_time: f32,
    /// The view turned by the recoil this frame, in radians.
    pub recoil_pitch: f32,
    pub recoil_yaw: f32,
    pub zoomed: bool,
    /// The scope's field of view when zoomed, in degrees (0 for none).
    pub zoom_fov: f32,
    /// True when the scope's picture is over the screen, and the hands and the
    /// weapon aren't drawn.
    pub scope_shown: bool,
    /// Bolts or grenades thrown by the player this frame.
    pub thrown: Vec<ThrownItem>,
    /// Optional detector beep `(sound, pitch)` and flash duration this frame.
    pub detector_beep: Option<(String, f32)>,
    pub detector_flash: f32,
}

/// The player's condition (`FNoolithActorStatus`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActorStatus {
    pub health: f32,
    pub power: f32,
    pub radiation: f32,
    pub weight: f32,
    pub max_weight: f32,
    pub cant_walk: bool,
    pub cant_sprint: bool,
    pub dead: bool,
}

fn atof(text: &str) -> f32 {
    noolith_data::text::atof(text) as f32
}

impl PlayerGame {
    /// Opens the player of a converted game's data folder: its system.ltx with the
    /// item configs, the catalogue on it, the hands (`actor_hud`), the ballistics
    /// (`bullet_manager`, with Shadow of Chernobyl's rule when manifest.json says
    /// so) and alife.ltx's time factor. There is no actor yet.
    pub fn open(data_dir: &str) -> Rc<PlayerGame> {
        let dir = data_dir.trim_end_matches(['/', '\\']).replace('\\', "/");
        // The C++ read <data>/configs only. The engine takes <data>/config when there's
        // no configs/system.ltx, and so does this.
        let mut config_dir = format!("{dir}/configs");
        if !std::path::Path::new(&format!("{config_dir}/system.ltx")).exists()
            && std::path::Path::new(&format!("{dir}/config/system.ltx")).exists()
        {
            config_dir = format!("{dir}/config");
        }
        let system_ini = Rc::new(Ini::load_file(&format!("{config_dir}/system.ltx")));
        let catalogue = Rc::new(ItemCatalogue::new(Some(system_ini.clone())));
        let hud = PlayerHud::new(Some(system_ini.clone()), "actor_hud");
        let mut ballistics = BallisticsConfig::default();
        ballistics.load(&system_ini, "bullet_manager");
        if let Ok(manifest) = std::fs::read_to_string(format!("{dir}/manifest.json")) {
            ballistics.shadow_of_chernobyl = manifest.contains("\"game\": \"soc\"");
        }
        // The keys as the game sets them out.
        let mut default_keys = KeyBindings::default();
        let controls = config_dir.clone();
        default_keys.load(&FileSystem {
            read: Rc::new(move |path: &str| {
                let file = path.strip_prefix("configs/").unwrap_or(path);
                DiskFiles.read(&format!("{controls}/{file}"))
            }),
            ..FileSystem::default()
        });
        let alife = Ini::load_file(&format!("{config_dir}/alife.ltx"));
        let time_factor = alife
            .read_string("alife", "time_factor")
            .map_or(10.0, |factor| atof(factor).max(0.0));
        Rc::new(PlayerGame {
            data_dir: dir,
            config_dir,
            system_ini,
            catalogue,
            actor: RefCell::new(None),
            hud: RefCell::new(hud),
            ballistics,
            difficulty: Cell::new(Difficulty::Stalker),
            weapon_time: Cell::new(0.0),
            last_moving: Cell::new(false),
            last_sprinting: Cell::new(false),
            last_hud_state: Cell::new(HudState::Hidden),
            time_factor,
            dropped: RefCell::new(Vec::new()),
            world: RefCell::new(World::default()),
            use_requested: Cell::new(false),
            pickup_candidate: Cell::new(0),
            attached_to: RefCell::new(Weak::new()),
            default_keys,
            detector: RefCell::new(None),
            artefact_vis: RefCell::new(BTreeMap::new()),
            detector_frame: RefCell::new(DetectorFrame::default()),
            alife_world_items: RefCell::new(BTreeMap::new()),
            hidden_world_items: RefCell::new(BTreeSet::new()),
        })
    }

    pub fn data_dir(&self) -> &str {
        &self.data_dir
    }

    pub fn system_ini(&self) -> &Rc<Ini> {
        &self.system_ini
    }

    pub fn catalogue(&self) -> &Rc<ItemCatalogue> {
        &self.catalogue
    }

    pub fn ballistics(&self) -> &BallisticsConfig {
        &self.ballistics
    }

    pub fn hud(&self) -> &RefCell<PlayerHud> {
        &self.hud
    }

    pub fn world(&self) -> &RefCell<World> {
        &self.world
    }

    pub fn actor(&self) -> Option<ActorRef> {
        self.actor.borrow().clone()
    }

    pub fn has_actor(&self) -> bool {
        self.actor.borrow().is_some()
    }

    /// `MakeNewActor`: makes a new game's actor, at the difficulty set.
    fn make_new_actor(&self) -> ActorRef {
        let actor = Rc::new(RefCell::new(Actor::default()));
        let configs = format!("{}/", self.config_dir);
        let read = |path: &str| DiskFiles.read(&format!("{configs}{path}"));
        {
            let mut a = actor.borrow_mut();
            a.new_game(&self.catalogue, Some(&read));
            a.set_difficulty(self.difficulty.get());
        }
        *self.actor.borrow_mut() = Some(actor.clone());
        actor
    }

    /// `NoolithActor`: returns the actor, made for a new game when there's none,
    /// and handed to the engine's game UI with what dropping and the use key do.
    pub fn actor_for(self: &Rc<Self>, core: Option<&Core>) -> ActorRef {
        let actor = match self.actor() {
            Some(actor) => actor,
            None => self.make_new_actor(),
        };
        let Some(core) = core else { return actor };
        let same = core
            .game_actor()
            .is_some_and(|current| Rc::ptr_eq(&current, &actor));
        if !same {
            core.set_game_actor(Some(actor.clone()));
        }
        let game_ui = core.game_ui();
        let attached = self
            .attached_to
            .borrow()
            .upgrade()
            .is_some_and(|ui| Rc::ptr_eq(&ui, &game_ui));
        if !same || !attached {
            // Thrown out of the inventory: in front of the actor, a little off the ground
            // (it falls from there).
            let game = Rc::downgrade(self);
            *game_ui.on_drop_item.borrow_mut() = Some(Rc::new(move |item: &Item| {
                let Some(game) = game.upgrade() else { return };
                let Some(actor) = game.actor() else { return };
                let (position, heading) = {
                    let a = actor.borrow();
                    (a.position, a.heading)
                };
                let at = [
                    position[0] + heading.sin() * 0.7,
                    position[1] + 1.0,
                    position[2] + heading.cos() * 0.7,
                ];
                let id = game.world.borrow_mut().add_dropped(item, &at);
                game.dropped.borrow_mut().push(id);
            }));
            let game = Rc::downgrade(self);
            *game_ui.on_use.borrow_mut() = Some(Rc::new(move || {
                if let Some(game) = game.upgrade() {
                    game.use_requested.set(true);
                }
            }));
            *self.attached_to.borrow_mut() = Rc::downgrade(&game_ui);
        }
        actor
    }

    /// `NewGameActor`: a new game's actor, with the levels' items cleared.
    pub fn new_game_actor(self: &Rc<Self>, core: Option<&Core>) {
        self.make_new_actor();
        self.dropped.borrow_mut().clear();
        self.world.borrow_mut().clear();
        self.alife_world_items.borrow_mut().clear();
        self.hidden_world_items.borrow_mut().clear();
        self.artefact_vis.borrow_mut().clear();
        self.pickup_candidate.set(0);
        if let Some(core) = core {
            core.set_game_actor(None);
        }
        self.actor_for(core);
    }

    /// `SetActorJson`: a saved actor over a new game's (its profile and the
    /// condition's rates).
    pub fn set_actor_json(self: &Rc<Self>, core: Option<&Core>, json: &str) -> bool {
        let actor = self.make_new_actor();
        let read = actor.borrow_mut().from_json(json, &self.catalogue);
        self.dropped.borrow_mut().clear();
        if let Some(core) = core {
            core.set_game_actor(None);
        }
        self.actor_for(core);
        read
    }

    pub fn actor_json(&self) -> String {
        self.actor()
            .map(|actor| actor.borrow().to_json())
            .unwrap_or_default()
    }

    /// `UpdateActor`: where the player is, which way they face (X-Ray's heading)
    /// and how they move. The actor's condition runs at the game's time factor.
    pub fn update_actor(
        self: &Rc<Self>,
        core: Option<&Core>,
        delta_seconds: f32,
        position: [f32; 3],
        heading: f32,
        motion: ActorMotion,
    ) {
        let actor = self.actor_for(core);
        {
            let mut a = actor.borrow_mut();
            a.position = position;
            a.heading = heading;
            if let Some(core) = core {
                a.level = core.level_name();
            }
            let m = Motion {
                moving: motion.moving,
                accelerated: motion.running || motion.sprinting,
                sprinting: motion.sprinting,
                jumped: motion.jumped,
            };
            a.update(delta_seconds * self.time_factor, delta_seconds, &m);
        }
        // The weapon and the hands follow in `update_weapon`.
        if let Some(core) = core.filter(|core| core.has_game_ui()) {
            // "You're too tired / overloaded to move" on the HUD.
            core.game_ui().show_move_attempt(motion.moving);
        }
        self.last_moving.set(motion.moving);
        self.last_sprinting.set(motion.sprinting);
    }

    /// `UpdateWeapon`: runs the weapon's frame (fire, reload, the hands), and
    /// returns its sounds and what to show. `view_fov` is the view's field of view
    /// in degrees, for the crosshair (0 for unknown).
    pub fn update_weapon(
        self: &Rc<Self>,
        core: Option<&Core>,
        delta_seconds: f32,
        eye: [f32; 3],
        direction: [f32; 3],
        shooter: ShooterMotion,
        view_fov: f32,
    ) -> WeaponFrameOut {
        let mut out = WeaponFrameOut::default();
        let actor = self.actor_for(core);
        // `g_game_difficulty` (the options): the actor's immunities and its weapons'
        // hit power.
        if let Some(core) = core {
            let d = match core.game_difficulty().clamp(0, 3) {
                0 => Difficulty::Novice,
                1 => Difficulty::Stalker,
                2 => Difficulty::Veteran,
                _ => Difficulty::Master,
            };
            if d != self.difficulty.get() || actor.borrow().difficulty() != d {
                self.difficulty.set(d);
                actor.borrow_mut().set_difficulty(d);
            }
        }
        let state = ShooterState {
            velocity: shooter.velocity,
            angular_velocity: shooter.angular_velocity,
            crouch: shooter.crouch,
            accelerated: shooter.accelerated,
            aiming: actor.borrow().weapon.zoomed(),
        };
        self.weapon_time.set(self.weapon_time.get() + delta_seconds);
        let ready = self.hud.borrow().ready();
        let frame = actor.borrow_mut().update_weapon(
            delta_seconds,
            &eye,
            &direction,
            &state,
            ready,
            self.weapon_time.get(),
        );
        // `CWeaponMagazined::switch2_Empty`: a magazine that runs out while
        // firing is reloaded, if there's ammo for it (`TryReload`). A click on
        // one already empty only clicks. Unreal's front end left it to the
        // player.
        if frame.magazine_empty && frame.want_reload {
            actor.borrow_mut().start_reload();
        }
        let mut params: Option<Rc<WeaponParams>> = actor.borrow().weapon.params().cloned();
        let add_sound = |out: &mut WeaponFrameOut,
                         params: &Option<Rc<WeaponParams>>,
                         name: &str,
                         count: i32|
         -> bool {
            let Some(sound) = params.as_ref().and_then(|p| p.sound(name)) else {
                return false;
            };
            for _ in 0..count {
                out.sounds.push(WeaponSoundPlay {
                    file: sound.file.clone(),
                    volume: sound.volume,
                    delay: sound.delay,
                });
            }
            true
        };
        let knife = params.as_ref().is_some_and(|p| p.knife);
        if frame.shot_count > 0 && !knife {
            let silencer = actor.borrow().active_item().is_some_and(|i| {
                params.as_ref().is_some_and(|p| {
                    p.silencer_status == 1 || (p.silencer_status == 2 && i.borrow().addons & 4 != 0)
                })
            });
            if !(silencer && add_sound(&mut out, &params, "snd_silncer_shot", frame.shot_count)) {
                add_sound(&mut out, &params, "snd_shoot", frame.shot_count);
            }
        }
        if frame.gl_shot_count > 0
            && !add_sound(&mut out, &params, "snd_shoot_grenade", frame.gl_shot_count)
        {
            add_sound(&mut out, &params, "snd_shoot", frame.gl_shot_count);
        }
        if frame.swing {
            add_sound(&mut out, &params, "snd_shoot", 1);
        }
        if frame.empty_click || frame.misfire {
            add_sound(&mut out, &params, "snd_empty", 1);
        }
        if let Some(core) = core.filter(|core| core.has_game_ui()) {
            // "Your weapon has jammed" on the HUD.
            core.game_ui()
                .show_weapon_frame(frame.misfire, frame.empty_click);
        }
        {
            let mut hud = self.hud.borrow_mut();
            hud.follow(&mut actor.borrow_mut(), &frame);
            hud.update(
                delta_seconds,
                self.last_moving.get(),
                self.last_sprinting.get(),
            );
            // The hands come up to aim while the weapon is zoomed.
            hud.update_aim(
                delta_seconds,
                actor.borrow().weapon.zoomed(),
                params.as_ref().map_or(0.25, |p| p.zoom_rotate_time),
            );
            // The hands' changes of state sound as the weapon's (`snd_draw`, `snd_holster`,
            // `snd_reload`).
            let hud_state = hud.state();
            if hud_state != self.last_hud_state.get() && hud.current().is_some() {
                let active = actor.borrow().active_item();
                let shown = active
                    .as_ref()
                    .and_then(|item| WeaponParams::get(&self.system_ini, &item.borrow().section));
                let was = params.clone();
                if shown.is_some() {
                    params = shown;
                }
                match hud_state {
                    HudState::Showing => {
                        add_sound(&mut out, &params, "snd_draw", 1);
                    }
                    HudState::Hiding => {
                        add_sound(&mut out, &params, "snd_holster", 1);
                    }
                    HudState::Reloading => {
                        let gl_mode = active.as_ref().is_some_and(|item| item.borrow().gl_mode);
                        let empty = active.as_ref().is_some_and(|item| item.borrow().ammo == 0);
                        if gl_mode {
                            if !add_sound(&mut out, &params, "snd_reload_grenade", 1) {
                                add_sound(&mut out, &params, "snd_reload", 1);
                            }
                        } else if !(empty && add_sound(&mut out, &params, "snd_reload_empty", 1)) {
                            add_sound(&mut out, &params, "snd_reload", 1);
                        }
                    }
                    HudState::Switching => {
                        add_sound(&mut out, &params, "snd_switch", 1);
                    }
                    _ => {}
                }
                params = was;
            }
            self.last_hud_state.set(hud_state);
        }
        out.shots = frame.shots.clone();
        out.launched_grenades = frame.launched_grenades.clone();
        if let Some(p) = params
            .as_ref()
            .filter(|p| (frame.shot_count > 0 || frame.gl_shot_count > 0) && !p.knife)
        {
            out.shot = true;
            out.gl_shot = frame.gl_shot_count > 0;
            out.flame_particles = if out.gl_shot {
                p.grenade_flame_particles.clone()
            } else {
                p.flame_particles.clone()
            };
            out.smoke_particles = p.smoke_particles.clone();
            out.shell_particles = if out.gl_shot {
                String::new()
            } else {
                p.shell_particles.clone()
            };
            out.light = p.light_enabled;
            out.light_color = p.light_color;
            out.light_range = p.light_range;
            out.light_time = p.light_time;
        }
        // The recoil this frame: X-Ray turns the view up by the climb
        // (`CWeaponShotEffector::ChangeHP`).
        {
            let mut a = actor.borrow_mut();
            let recoil = a.weapon.recoil();
            out.recoil_pitch = recoil.delta_pitch();
            out.recoil_yaw = recoil.delta_yaw();
        }
        let a = actor.borrow();
        out.zoomed = a.weapon.zoomed();
        let addons = a.active_item().map_or(0, |item| item.borrow().addons);
        out.zoom_fov = match &params {
            Some(p) if out.zoomed && a.weapon.gl_mode() => p.ironsight_zoom_factor * 0.75,
            Some(p) if out.zoomed => p.zoom_fov(addons),
            _ => 0.0,
        };
        // The scope's picture is over the screen, so the hands and the weapon aren't
        // drawn (`CWeapon::need_renderable`).
        out.scope_shown =
            core.is_some_and(|core| core.has_game_ui() && core.game_ui().is_scope_shown());
        // The crosshair spreads by the view's field of view.
        if let Some(core) = core.filter(|core| view_fov > 0.0 && core.ui.borrow().is_some()) {
            core.ui_context().borrow_mut().view_fov = view_fov;
        }
        drop(a);
        out.thrown = actor.borrow_mut().take_thrown_items();
        let det_frame = self.update_detector_and_artefacts(core, &actor, delta_seconds, eye);
        if det_frame.beep && !det_frame.beep_sound.is_empty() {
            out.detector_beep = Some((
                det_frame.beep_sound.clone(),
                det_frame.beep_frequency.clamp(0.5, 3.0),
            ));
        }
        out.detector_flash = det_frame.flash_seconds;
        *self.detector_frame.borrow_mut() = det_frame;
        out
    }

    /// Returns whether a `WorldItem` is currently hidden until revealed by a detector.
    pub fn is_world_item_hidden(&self, world_id: u32) -> bool {
        self.hidden_world_items.borrow().contains(&world_id)
    }

    /// Returns the script-driven world position of an online A-Life artefact
    /// following a patrol path (`CArtefact:FollowByPath`), if `world_id` is one.
    pub fn moved_alife_artefact_pos(&self, core: &Core, world_id: u32) -> Option<[f32; 3]> {
        let sid = self
            .alife_world_items
            .borrow()
            .iter()
            .find_map(|(&sid, &wid)| (wid == world_id).then_some(sid))?;
        let gobj = core.find_object(sid)?;
        let o = gobj.try_borrow().ok()?;
        o.world.artefact_path.as_ref().map(|_| o.desc.position)
    }

    /// Returns the most recent `DetectorFrame`.
    pub fn detector_frame(&self) -> DetectorFrame {
        self.detector_frame.borrow().clone()
    }

    fn update_detector_and_artefacts(
        &self,
        core: Option<&Core>,
        actor: &ActorRef,
        dt: f32,
        eye: [f32; 3],
    ) -> DetectorFrame {
        // Sync online unowned A-Life artefacts onto `self.world` so they spawn 3D models
        // and can be revealed & picked up with `kUSE`.
        if let Some(core) = core
            && let Some(alife) = core.alife()
        {
            let mut map = self.alife_world_items.borrow_mut();
            let gone: Vec<u16> = map
                .keys()
                .copied()
                .filter(|&sid| {
                    core.find_object(sid).is_none()
                        || alife
                            .object(sid)
                            .is_none_or(|s| s.borrow().parent_id != 0xFFFF)
                })
                .collect();
            for sid in gone {
                map.remove(&sid);
                let key = format!("alife:{sid}");
                if let Some(wid) = self.world.borrow_mut().remove_by_spawn_key(&key) {
                    self.hidden_world_items.borrow_mut().remove(&wid);
                    self.artefact_vis.borrow_mut().remove(&wid);
                }
            }
            for (&sid, gobj) in core.objects.borrow().iter() {
                if sid == 0 || map.contains_key(&sid) {
                    continue;
                }
                let Some(sobj) = alife.object(sid) else {
                    continue;
                };
                let (is_art, section) = {
                    let s = sobj.borrow();
                    (
                        s.parent_id == 0xFFFF && s.kind.is(Kind::Artefact),
                        s.section_name.clone(),
                    )
                };
                if !is_art {
                    continue;
                }
                let pos = gobj.borrow().desc.position;
                let key = format!("alife:{sid}");
                let wid = self.world.borrow_mut().add_spawned(&WorldItem {
                    section,
                    spawn_key: key,
                    position: pos,
                    ..WorldItem::default()
                });
                if wid != 0 {
                    map.insert(sid, wid);
                    self.dropped.borrow_mut().push(wid);
                }
            }
        }

        let (det_active, det_section, actor_pos) = {
            let a = actor.borrow();
            let sec = a
                .detector_active
                .then(|| a.inventory.item_from_slot(DETECTOR_SLOT))
                .flatten()
                .map(|it| it.borrow().section.clone());
            (a.detector_active && sec.is_some(), sec, a.position)
        };

        let mut around: Vec<(u32, Option<u16>, DetectedArtefact)> = Vec::new();
        {
            let world = self.world.borrow();
            let rev_alife: BTreeMap<u32, u16> = self
                .alife_world_items
                .borrow()
                .iter()
                .map(|(&sid, &wid)| (wid, sid))
                .collect();
            for w in world.items() {
                let is_art = self
                    .catalogue
                    .get(&w.section)
                    .is_some_and(|info| info.kind == ItemKind::Artefact)
                    || w.section.starts_with("af_");
                if !is_art {
                    continue;
                }
                let mut det = DetectedArtefact {
                    id: (w.id & 0xFFFF) as u16,
                    position: w.position,
                    ..DetectedArtefact::default()
                };
                read_artefact_detection(&self.system_ini, &w.section, &mut det);
                if rev_alife.contains_key(&w.id) && det.rank > 0 {
                    // Anomaly-zone spawned ranked artefacts start hidden in CoP until a detector
                    // comes within `af_vis_radius`.
                    det.can_hide = true;
                }
                around.push((w.id, rev_alife.get(&w.id).copied(), det));
            }
        }

        let mut frame = DetectorFrame::default();
        if det_active && let Some(sec) = det_section {
            let mut slot = self.detector.borrow_mut();
            if slot.as_ref().is_none_or(|(s, _)| *s != sec) {
                *slot =
                    DetectorParams::load(&self.system_ini, &sec).map(|p| (sec, Detector::new(p)));
            }
            if let Some((_, det)) = slot.as_mut() {
                let list: Vec<DetectedArtefact> =
                    around.iter().map(|(_, _, d)| d.clone()).collect();
                let hand_pos = [actor_pos[0], actor_pos[1] + 1.2, actor_pos[2]];
                frame = det.update(dt, &hand_pos, &eye, &list);
            }
        } else if let Some((_, det)) = self.detector.borrow_mut().as_mut() {
            det.reset();
        }

        let mut vis_map = self.artefact_vis.borrow_mut();
        let mut hidden = self.hidden_world_items.borrow_mut();
        hidden.clear();
        for (wid, sid, det) in &around {
            if !det.can_hide {
                continue;
            }
            let entry = vis_map.entry(*wid).or_default();
            if frame.seen.contains(&det.id) {
                entry.show();
            } else {
                entry.update(dt, det.rank);
            }
            if !entry.visible {
                hidden.insert(*wid);
            }
            if let (Some(core), Some(sid)) = (core, sid)
                && let Some(gobj) = core.find_object(*sid)
                && let Ok(mut o) = gobj.try_borrow_mut()
            {
                o.world.artefact_visible = entry.visible;
            }
        }
        frame
    }

    /// `ReleaseWeapon`: the fire key is let go (through the game's UI, which holds
    /// the keys, when it is active).
    pub fn release_weapon(&self, core: Option<&Core>) {
        if let Some(core) =
            core.filter(|core| core.is_game_ui_active() && core.game_actor().is_some())
        {
            core.game_ui().release_weapon();
            return;
        }
        if let Some(actor) = self.actor() {
            actor.borrow_mut().release_weapon();
        }
    }

    /// `HitActor`: the player is hit. Returns their condition after it.
    pub fn hit_actor(self: &Rc<Self>, core: Option<&Core>, hit: &Hit) -> ActorStatus {
        let actor = self.actor_for(core);
        actor.borrow_mut().take_hit(hit);
        self.actor_status()
    }

    /// `GetActorHitProbability`: returns how likely a shot at the player is to hit
    /// (1 with no actor).
    pub fn hit_probability(&self) -> f32 {
        self.actor()
            .map_or(1.0, |actor| actor.borrow().hit_probability())
    }

    pub fn set_difficulty(&self, difficulty: Difficulty) {
        self.difficulty.set(difficulty);
        if let Some(actor) = self.actor() {
            actor.borrow_mut().set_difficulty(difficulty);
        }
    }

    /// `GetActorStatus`.
    pub fn actor_status(&self) -> ActorStatus {
        let Some(actor) = self.actor() else {
            return ActorStatus::default();
        };
        let a = actor.borrow();
        let c: &ActorCondition = &a.condition;
        let weight = a.inventory.total_weight();
        let max_weight = a.max_carry_weight();
        ActorStatus {
            health: c.health,
            power: c.power,
            radiation: c.radiation,
            weight,
            max_weight,
            // `CActor::CanWalk`: out of breath, or more than half again too heavy.
            cant_walk: c.is_cant_walk() || weight > max_weight + 10.0,
            cant_sprint: c.is_cant_sprint() || weight > max_weight,
            dead: c.is_dead(),
        }
    }

    /// `SetGameUiActive`: turns the game's UI on (the actor handed to it) or off
    /// (its dialogs closed).
    pub fn set_game_ui_active(self: &Rc<Self>, core: &Core, active: bool) {
        if active {
            self.actor_for(Some(core));
        } else if core.has_game_ui() {
            Self::close_game_dialogs(core);
        }
        core.set_game_ui_active(active);
    }

    /// `GameUiKey`: a game key (inventory, PDA, the weapon's keys) while a level is
    /// played.
    pub fn game_ui_key(self: &Rc<Self>, core: &Core, dik: i32, down: bool) -> bool {
        if !core.is_game_ui_active() || core.is_main_menu_active() {
            return false;
        }
        self.actor_for(Some(core));
        core.game_ui().on_game_key(dik, down)
    }

    /// `GameUiKey` with or without the game's UI: when the game's UI is active it
    /// is [`Self::game_ui_key`] (the game's UI and the player's own bindings).
    /// Otherwise, the weapon's keys reach the actor by the game's default bindings,
    /// the use key is noted (for what's lying about to be picked up), and the other
    /// keys do nothing.
    pub fn game_key(self: &Rc<Self>, core: Option<&Core>, dik: i32, down: bool) -> bool {
        if let Some(core) = core.filter(|core| core.is_game_ui_active()) {
            return self.game_ui_key(core, dik, down);
        }
        let action = self.default_keys.bind_of_key(dik);
        if action == "use" {
            if down {
                self.use_requested.set(true);
            }
            return down;
        }
        !action.is_empty() && self.actor_for(core).borrow_mut().weapon_key(&action, down)
    }

    /// Returns the action bound to `dik` in the engine's bindings (when running)
    /// or in the game's `default_controls.ltx`.
    pub fn bind_of_key(&self, core: Option<&Core>, dik: i32) -> String {
        match core {
            Some(core) => core.bindings().borrow().bind_of_key(dik).to_owned(),
            None => self.default_keys.bind_of_key(dik).to_owned(),
        }
    }

    pub fn is_game_dialog_open(core: &Core) -> bool {
        core.is_game_ui_active() && core.has_game_ui() && core.game_ui().any_dialog()
    }

    pub fn close_game_dialogs(core: &Core) {
        if core.has_game_ui() {
            let game = core.game_ui();
            game.show_inventory(false);
            game.show_pda(false, "");
        }
    }

    /// `TakeDroppedItems`: returns the world items thrown out since the last call.
    pub fn take_dropped(&self) -> Vec<u32> {
        std::mem::take(&mut *self.dropped.borrow_mut())
    }

    /// `SetWorldLevel`: sets the level whose items are lying about, queuing any
    /// previously dropped items on this level for the front end to spawn.
    pub fn set_world_level(&self, level: &str) {
        self.alife_world_items.borrow_mut().clear();
        self.hidden_world_items.borrow_mut().clear();
        let mut world = self.world.borrow_mut();
        world.set_level(&noolith_data::text::lower(level));
        let restored: Vec<u32> = world
            .items()
            .iter()
            .filter(|w| w.spawn_key.is_empty())
            .map(|w| w.id)
            .collect();
        drop(world);
        *self.dropped.borrow_mut() = restored;
        self.pickup_candidate.set(0);
    }

    /// `UpdatePickup`: returns the item the player could pick up now (0 for none),
    /// among those `visible` says can be seen. The HUD's pick-up icon follows it.
    pub fn update_pickup(
        &self,
        core: Option<&Core>,
        feet: [f32; 3],
        eye: [f32; 3],
        direction: [f32; 3],
        visible: &dyn Fn(u32) -> bool,
    ) -> u32 {
        let alive = self
            .actor()
            .is_some_and(|actor| !actor.borrow().condition.is_dead());
        let candidate = if alive {
            self.world.borrow().pickup_candidate(
                &feet,
                &eye,
                &direction,
                Some(&|w: &WorldItem| !self.is_world_item_hidden(w.id) && visible(w.id)),
            )
        } else {
            0
        };
        self.pickup_candidate.set(candidate);
        if let Some(core) = core.filter(|core| core.game_actor().is_some())
            && let Some(hud) = core.game_ui().get_hud()
        {
            let info = self
                .world
                .borrow()
                .find(candidate)
                .and_then(|w| self.catalogue.get(&w.section));
            hud.set_pickup_item(info.as_deref());
        }
        candidate
    }

    pub fn peek_use_request(&self) -> bool {
        self.use_requested.get()
    }

    pub fn take_use_request(&self) -> bool {
        self.use_requested.replace(false)
    }

    /// `ShowUseTip`: the HUD's tip for what the player looks at (65535 for
    /// nothing), or else the pick-up's.
    pub fn show_use_tip(&self, core: &Core, looked_at: u16) {
        if !core.has_game_ui() {
            return;
        }
        let Some(hud) = core.game_ui().get_hud() else {
            return;
        };
        let mut tip = if looked_at != 0xFFFF {
            core.use_tip_of(looked_at)
        } else {
            String::new()
        };
        if tip.is_empty() && self.pickup_candidate.get() != 0 {
            tip = "inventory_item_use".to_string();
        }
        hud.set_use_tip(&tip);
    }

    /// `PickUp`: puts a world item into the player's things. Returns false if it
    /// can't be taken.
    pub fn pick_up(self: &Rc<Self>, core: Option<&Core>, id: u32) -> bool {
        let actor = self.actor_for(core);
        let Some(item) = self.world.borrow().find(id).cloned() else {
            return false;
        };
        if let Some(sid_str) = item.spawn_key.strip_prefix("alife:")
            && let Ok(sid) = sid_str.parse::<u16>()
            && let Some(core) = core
            && let Some(alife) = core.alife()
            && let Some(sobj) = alife.object(sid)
        {
            self.world.borrow_mut().take(id);
            self.alife_world_items.borrow_mut().remove(&sid);
            self.hidden_world_items.borrow_mut().remove(&id);
            self.artefact_vis.borrow_mut().remove(&id);
            if self.pickup_candidate.get() == id {
                self.pickup_candidate.set(0);
            }
            alife.move_item(&sobj, 0);
            core.sync_actor_inventory();
            return true;
        }
        if !actor.borrow_mut().take_world_item(&item) {
            return false;
        }
        self.world.borrow_mut().take(id);
        if self.pickup_candidate.get() == id {
            self.pickup_candidate.set(0);
        }
        if let Some(core) = core {
            core.sync_actor_inventory();
        }
        true
    }

    pub fn world_json(&self) -> String {
        self.world.borrow().to_json()
    }

    /// `SetWorldJson`: sets the levels' items as saved (empty for none).
    pub fn set_world_json(&self, json: &str) -> bool {
        self.dropped.borrow_mut().clear();
        self.pickup_candidate.set(0);
        if json.is_empty() {
            self.world.borrow_mut().clear();
            return true;
        }
        self.world.borrow_mut().from_json(json)
    }

    /// `IsWeaponShown`: whether the hands may show the weapon (the scripts haven't
    /// hidden or blocked it).
    pub fn weapon_shown(core: Option<&Core>) -> bool {
        core.is_none_or(|core| core.weapon_shown() && !core.weapon_blocked())
    }
}

/// The UI's input (`FNoolithScriptEngine::Ui*`): the main menu when it is up,
/// or else the game's dialogs while a level is played. Each returns true if the
/// UI took it.
impl Core {
    /// Returns the game's dialogs while a level is played and the main menu isn't
    /// up.
    fn game_dialogs(&self) -> Option<Rc<noolith_data::ui::game::GameUi>> {
        (!self.is_main_menu_active() && self.is_game_ui_active() && self.game_actor().is_some())
            .then(|| self.game_ui())
    }

    pub fn ui_mouse_move(&self, x: f32, y: f32) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_mouse_move(x, y);
        }
        self.game_dialogs()
            .is_some_and(|game| game.any_dialog() && game.holder.on_mouse_move(x, y))
    }

    pub fn ui_mouse_button(&self, button: i32, down: bool) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_mouse_button(button, down);
        }
        self.game_dialogs()
            .is_some_and(|game| game.any_dialog() && game.holder.on_mouse_button(button, down))
    }

    pub fn ui_mouse_wheel(&self, delta: f32) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_mouse_wheel(delta);
        }
        self.game_dialogs()
            .is_some_and(|game| game.any_dialog() && game.holder.on_mouse_wheel(delta))
    }

    pub fn ui_key(&self, dik: i32, down: bool) -> bool {
        // A sequence playing (a film, slides, tips) sees the key first.
        if down && self.tutorial_key(dik) {
            return true;
        }
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_key(dik, down);
        }
        self.game_dialogs()
            .is_some_and(|game| game.on_game_key(dik, down))
    }

    pub fn ui_key_hold(&self, dik: i32) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_key_hold(dik);
        }
        self.game_dialogs()
            .is_some_and(|game| game.any_dialog() && game.holder.on_key_hold(dik))
    }

    pub fn ui_text_input(&self, text: &str) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.on_text_input(text);
        }
        self.game_dialogs()
            .is_some_and(|game| game.any_dialog() && game.holder.on_text_input(text))
    }

    /// `UiNeedsCursor`: the main menu's dialogs, or a game dialog open.
    pub fn ui_needs_cursor(&self) -> bool {
        if self.is_main_menu_active() {
            return self.main_menu().holder.need_cursor();
        }
        PlayerGame::is_game_dialog_open(self)
    }

    /// `GetMenuMusic`: returns the main menu's tracks, and whether they play in a
    /// random order.
    pub fn menu_music(&self) -> (Vec<String>, bool) {
        if self.ui.borrow().is_none() {
            return (Vec::new(), false);
        }
        let context = self.ui_context();
        let c = context.borrow();
        (c.menu_music.clone(), c.menu_music_random)
    }
}
