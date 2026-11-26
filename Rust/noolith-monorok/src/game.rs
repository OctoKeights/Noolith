//! The player's game while a level is played on Monorok: wraps
//! [`PlayerGame`] (`CActorCondition`, inventory, weapons, detectors, key
//! bindings), polls DirectInput keys & mouse buttons (`keys.rs`), updates
//! stamina/movement limits/death, plays weapon & detector sounds, and records
//! [`WeaponFrameOut`] shots & thrown missiles for `bullets.rs` and `hands.rs`.
//! Port of `UNoolithGameUiSubsystem::UpdateActor` (`NoolithGameUi.cpp` on
//! `unreal-last`) and `game.rs` (on `bevy-last`).

use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

use monorok::EngineContext;
use monorok::input::{InputEvent, KeyCode, MouseButton};
use noolith_data::occlusion::SomMesh;
use noolith_game::game_ui::UiCommand;
use noolith_game::player as rules;
use noolith_script::player::{ActorMotion, PlayerGame, ShooterMotion, WeaponFrameOut};

use crate::keys;
use crate::player::LevelPlayer;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::{PlaySound, SoundSystem};
use crate::space;
use crate::torch::PlayerTorch;

const MOVING_THRESHOLD: f32 = 0.1;

/// CLI `--weapon <slot> [--fire] [--aim]` startup configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartWeapon {
    pub slot: Option<i32>,
    pub fire: bool,
    pub aim: bool,
}

/// Active [`PlayerGame`] session across levels of the same game.
pub struct GameSession {
    pub player: Rc<PlayerGame>,
    pub weapon_frame: WeaponFrameOut,
    pub start_weapon: StartWeapon,
    prev_keys_down: BTreeSet<KeyCode>,
    prev_mouse_down: BTreeSet<MouseButton>,
    was_blocked: bool,
}

impl GameSession {
    #[must_use]
    pub fn open(game_dir: &Path, start_weapon: StartWeapon) -> Self {
        let folder = game_dir.to_string_lossy().replace('\\', "/");
        let folder = folder.trim_end_matches('/');
        let player = PlayerGame::open(folder);
        player.new_game_actor(None);
        if let Some(slot) = start_weapon.slot {
            player.actor_for(None).borrow_mut().select_slot(slot);
        }
        Self {
            player,
            weapon_frame: WeaponFrameOut::default(),
            start_weapon,
            prev_keys_down: BTreeSet::new(),
            prev_mouse_down: BTreeSet::new(),
            was_blocked: false,
        }
    }

    #[must_use]
    pub fn matches_dir(&self, game_dir: &Path) -> bool {
        let folder = game_dir.to_string_lossy().replace('\\', "/");
        let folder = folder.trim_end_matches('/');
        self.player.data_dir() == folder
    }

    pub fn enter_level(&mut self, level_name: &str) {
        self.player.set_world_level(level_name);
        self.weapon_frame = WeaponFrameOut::default();
    }

    pub fn leave_level(&mut self, scripts: Option<&Scripts>) {
        let core = scripts.map(|s| s.engine.core());
        self.player.release_weapon(core);
        self.weapon_frame = WeaponFrameOut::default();
        self.prev_keys_down.clear();
        self.prev_mouse_down.clear();
    }

    /// Dispatches a synthetic DirectInput key press+release (`noolith.Key`).
    pub fn press_dik(
        &mut self,
        dik: i32,
        ui_captures: bool,
        scripts: Option<&Scripts>,
        torch: Option<&mut PlayerTorch>,
        level_player: Option<&LevelPlayer>,
        queued_ui_cmds: &mut Vec<UiCommand>,
    ) -> Option<String> {
        if dik == 0 {
            return None;
        }
        if ui_captures {
            if let Some(sc) = scripts {
                let core = sc.engine.core();
                core.ui_key(dik, true);
                core.ui_key(dik, false);
            }
            return None;
        }
        let core = scripts.map(|s| s.engine.core());
        let action = self.player.bind_of_key(core, dik);
        if action == "torch"
            && let (Some(t), Some(lp)) = (torch, level_player)
        {
            return t.toggle(lp.rules.yaw, lp.rules.pitch);
        }
        if self.player.game_key(core, dik, true) {
            self.player.game_key(core, dik, false);
            return None;
        }
        if action == "quick_save" {
            if !self.player.actor_status().dead {
                queued_ui_cmds.push(UiCommand::SaveGame("quicksave".to_owned()));
                if let Some(c) = core.filter(|c| c.has_game_ui()) {
                    c.game_ui().add_custom_static("game_saved", true);
                }
            }
        } else if action == "quick_load" {
            queued_ui_cmds.push(UiCommand::LoadLastSave);
        } else if dik == 0x01
            && let Some(c) = core
        {
            self.player.release_weapon(Some(c));
            c.execute_console("main_menu on");
        }
        None
    }

    /// Polls physical keys, mouse buttons, and typed character DirectInput keys
    /// for the active frame. Returns an optional torch click sound name.
    #[allow(clippy::too_many_arguments)]
    pub fn poll_keys(
        &mut self,
        events: &[InputEvent],
        menu_open: bool,
        console_open: bool,
        ui_captures: bool,
        paused: bool,
        unattended: bool,
        input_enabled: bool,
        scripts: Option<&Scripts>,
        mut torch: Option<&mut PlayerTorch>,
        level_player: &LevelPlayer,
        queued_ui_cmds: &mut Vec<UiCommand>,
        ctx: &EngineContext,
    ) -> Option<String> {
        let core = scripts.map(|s| s.engine.core());
        let cur_keys: BTreeSet<KeyCode> = keys::ALL_KEY_CODES
            .iter()
            .copied()
            .filter(|&k| ctx.is_key_down(k))
            .collect();
        let cur_mouse: BTreeSet<MouseButton> = keys::ALL_MOUSE_BUTTONS
            .into_iter()
            .filter(|&b| ctx.is_mouse_down(b))
            .collect();

        let blocked =
            menu_open || console_open || ui_captures || paused || unattended || !input_enabled;
        if blocked {
            if !self.was_blocked {
                self.player.release_weapon(core);
            } else if !menu_open && !console_open && !ui_captures && !paused {
                let actor = self.player.actor_for(core);
                if self.start_weapon.fire {
                    actor.borrow_mut().weapon_key("wpn_fire", true);
                }
                if self.start_weapon.aim {
                    actor.borrow_mut().weapon_key("wpn_zoom", true);
                }
            }
            self.was_blocked = true;
            self.prev_keys_down = cur_keys;
            self.prev_mouse_down = cur_mouse;
            return None;
        }
        self.was_blocked = false;

        // 1. Releases first (trigger & zoom).
        for &k in self.prev_keys_down.difference(&cur_keys) {
            let dik = keys::dik_of_key(k);
            if dik != 0 {
                self.player.game_key(core, dik, false);
            }
        }
        for &b in self.prev_mouse_down.difference(&cur_mouse) {
            let dik = keys::dik_of_button(b);
            if dik != 0 {
                self.player.game_key(core, dik, false);
            }
        }

        let mut torch_click = None;

        // 2. Presses from physical `KeyCode` + `MouseButton` (plus synthetic `InputEvent`
        //    presses injected in headless tests where `ctx.is_key_down` is false).
        let mut pressed_diks: Vec<(i32, bool)> = Vec::new();
        for &k in cur_keys.difference(&self.prev_keys_down) {
            let dik = keys::dik_of_key(k);
            if dik != 0 {
                pressed_diks.push((dik, false));
            }
        }
        for &b in cur_mouse.difference(&self.prev_mouse_down) {
            let dik = keys::dik_of_button(b);
            if dik != 0 {
                pressed_diks.push((dik, false));
            }
        }
        for ev in events {
            match *ev {
                InputEvent::KeyPressed(k)
                    if !cur_keys.contains(&k) && !self.prev_keys_down.contains(&k) =>
                {
                    let dik = keys::dik_of_key(k);
                    if dik != 0 {
                        pressed_diks.push((dik, true));
                    }
                }
                InputEvent::MouseButtonPressed(b)
                    if !cur_mouse.contains(&b) && !self.prev_mouse_down.contains(&b) =>
                {
                    let dik = keys::dik_of_button(b);
                    if dik != 0 {
                        pressed_diks.push((dik, true));
                    }
                }
                _ => {}
            }
        }

        let scroll = ctx.scroll_delta();
        if scroll.abs() > 0.05 {
            let actor = self.player.actor_for(core);
            let cur_slot = actor.borrow().active_slot;
            if cur_slot >= 1 {
                let next_slot = if scroll > 0.0 {
                    if cur_slot <= 1 { 4 } else { cur_slot - 1 }
                } else if cur_slot >= 4 {
                    1
                } else {
                    cur_slot + 1
                };
                actor.borrow_mut().select_slot(next_slot);
            }
        }

        for (dik, auto_release) in pressed_diks {
            let action = self.player.bind_of_key(core, dik);
            if action == "torch" || dik == noolith_data::ui::input::key_code_from_name("L") {
                if let Some(t) = torch.as_deref_mut() {
                    torch_click = t.toggle(level_player.rules.yaw, level_player.rules.pitch);
                }
                continue;
            }
            if self.player.game_key(core, dik, true) {
                if auto_release {
                    self.player.game_key(core, dik, false);
                }
                continue;
            }
            if action == "quick_save" {
                if !self.player.actor_status().dead {
                    queued_ui_cmds.push(UiCommand::SaveGame("quicksave".to_owned()));
                    if let Some(c) = core.filter(|c| c.has_game_ui()) {
                        c.game_ui().add_custom_static("game_saved", true);
                    }
                }
                continue;
            }
            if action == "quick_load" {
                queued_ui_cmds.push(UiCommand::LoadLastSave);
                break;
            }
            if dik == 0x01
                && let Some(c) = core
            {
                self.player.release_weapon(Some(c));
                c.execute_console("main_menu on");
                break;
            }
        }

        self.prev_keys_down = cur_keys;
        self.prev_mouse_down = cur_mouse;
        torch_click
    }

    /// Steps actor condition, stamina, weapon fire/reload/zoom, recoil, and
    /// 2D weapon sounds (`UpdateActor`).
    #[allow(clippy::too_many_arguments)]
    pub fn step_actor_and_weapon(
        &mut self,
        dt: f32,
        paused: bool,
        dialog_open: bool,
        game_dir: &Path,
        shell: &Shell,
        level_player: &mut LevelPlayer,
        scripts: Option<&Scripts>,
        vert_fov_deg: f32,
        viewport: (u32, u32),
        sound_sys: &mut SoundSystem,
        som: Option<&SomMesh>,
        ctx: &mut EngineContext,
    ) {
        if paused {
            self.weapon_frame.shots.clear();
            self.weapon_frame.sounds.clear();
            self.weapon_frame.thrown.clear();
            self.weapon_frame.launched_grenades.clear();
            self.weapon_frame.detector_beep = None;
            self.weapon_frame.detector_flash = 0.0;
            self.weapon_frame.shot = false;
            self.weapon_frame.recoil_pitch = 0.0;
            self.weapon_frame.recoil_yaw = 0.0;
            return;
        }
        if level_player.rules.waiting || dt <= 0.0 {
            self.weapon_frame = WeaponFrameOut::default();
            return;
        }

        let core = scripts.map(|s| s.engine.core());
        let [vx, vy, vz] = level_player.rules.velocity;
        let moving = vx.hypot(vz) > MOVING_THRESHOLD;
        let motion = ActorMotion {
            moving,
            running: true,
            sprinting: moving && level_player.rules.is_sprinting(),
            jumped: level_player.rules.take_jumped(),
        };
        let feet_xray = space::xray_position(level_player.feet());
        self.player
            .update_actor(core, dt, feet_xray, level_player.rules.yaw, motion);
        if let Some(c) = core {
            for hit in c.take_actor_hits() {
                self.player.hit_actor(Some(c), &hit);
            }
        }
        let status = self.player.actor_status();
        level_player
            .rules
            .set_movement_limits(status.cant_walk || dialog_open, status.cant_sprint);
        level_player.rules.set_dead(status.dead);

        let eye_mono = level_player.eye();
        let eye_xray = space::xray_position(eye_mono);
        let shooter = ShooterMotion {
            velocity: (vx * vx + vy * vy + vz * vz).sqrt(),
            angular_velocity: level_player.rules.angular_velocity.to_radians(),
            crouch: level_player.rules.crouched,
            accelerated: motion.running || motion.sprinting,
        };
        let out = self.player.update_weapon(
            core,
            dt,
            eye_xray,
            level_player.rules.view(),
            shooter,
            vert_fov_deg,
        );
        for snd in &out.sounds {
            let _ = sound_sys.play(
                game_dir,
                &PlaySound::sfx_2d(snd.file.clone(), snd.volume),
                som,
                eye_mono,
                shell,
                ctx,
            );
        }
        if let Some((ref beep_snd, pitch)) = out.detector_beep {
            let mut req = PlaySound::sfx_2d(beep_snd.clone(), 1.0);
            req.pitch = pitch;
            let _ = sound_sys.play(game_dir, &req, som, eye_mono, shell, ctx);
        }
        if out.recoil_pitch != 0.0 || out.recoil_yaw != 0.0 {
            level_player.rules.recoil(out.recoil_pitch, out.recoil_yaw);
        }
        let aspect = (viewport.0.max(1) as f32) / (viewport.1.max(1) as f32);
        level_player.rules.zoom_fov = if out.zoom_fov > 0.0 {
            rules::horizontal_fov(out.zoom_fov, aspect)
        } else {
            0.0
        };
        self.weapon_frame = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_session_opens_actor_and_processes_synthetic_keys() {
        let dir = std::env::temp_dir().join(format!("noolith-game-sess-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("configs")).unwrap();
        std::fs::write(
            dir.join("configs/system.ltx"),
            "[actor]\nmax_item_mass = 50\n",
        )
        .unwrap();

        let mut sess = GameSession::open(&dir, StartWeapon::default());
        assert!(sess.matches_dir(&dir));
        sess.enter_level("zaton");

        let mut torch = PlayerTorch::load(&dir, false, 0.0, 0.0);
        let lp = LevelPlayer::new(
            Some((monorok::core::Vec3::ZERO, 0.0)),
            monorok::core::Vec3::splat(-10.0),
            monorok::core::Vec3::splat(10.0),
            None,
            None,
        );
        let mut cmds = Vec::new();
        let dik_l = noolith_data::ui::input::key_code_from_name("L");
        let events = vec![InputEvent::KeyPressed(KeyCode::KeyL)];
        let ctx = EngineContext::default();
        let _ = sess.poll_keys(
            &events,
            false,
            false,
            false,
            false,
            false,
            true,
            None,
            Some(&mut torch),
            &lp,
            &mut cmds,
            &ctx,
        );
        assert!(torch.is_on(), "typing 'l' toggles the torch on");
        let _ = sess.press_dik(dik_l, false, None, Some(&mut torch), Some(&lp), &mut cmds);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
