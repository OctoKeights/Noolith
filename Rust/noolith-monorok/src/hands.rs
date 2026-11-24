//! First-person hands, weapon, and secondary left-hand detector on Monorok
//! (`[actor_hud]`), plus muzzle-flash/detector `PointLight`s and shot particle
//! triggers. Port of `UNoolithPlayerHudComponent` (`NoolithPlayerHud.cpp` on
//! `unreal-last`) and `hands.rs` (on `bevy-last`).

use std::path::Path;
use std::rc::Rc;

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::{Entity, PointLight, Transform};
use noolith_data::game::items::DETECTOR_SLOT;
use noolith_data::game::player_hud::{HudItemDesc, HudMeasures, PlayerHud};
use noolith_data::game::weapon::WeaponParams;
use noolith_game::animation::{Animator, Skeleton};
use noolith_game::player as rules;
use noolith_script::engine::Core;
use noolith_script::player::{PlayerGame, WeaponFrameOut};

use crate::lamps::lumens_of;
use crate::level::draw_settings;
use crate::materials::DrawSettings;
use crate::models::{self, AnimatedInstance, Placing, RuntimeModel, RuntimeModels};
use crate::shell::Shell;
use crate::{log_debug, log_trace, log_warn, space};

/// Aspect ratio above which X-Ray uses `16x9` HUD measures (`UICore::is_widescreen`).
const WIDE_SCREEN: f32 = 1.4;

/// Uniform near-scale keeping the HUD weapon inside the player's `0.35 m`
/// collision capsule so nearby walls never clip the barrel.
pub const HANDS_NEAR: f32 = 0.2;

const FLASH_AHEAD: f32 = 0.2;
const BARREL_FALLBACK: f32 = 0.6;

/// Particle burst emitted by a weapon shot (`particles.rs`).
#[derive(Clone, Debug)]
pub struct ShotParticleBurst {
    pub effect: String,
    pub transform: Transform,
}

#[must_use]
pub fn placing(measures: &HudMeasures, monolithic: bool) -> (Transform, Transform) {
    let item = space::xray_hud_offset(measures.item_position, measures.item_orientation);
    if monolithic {
        (item, Transform::IDENTITY)
    } else {
        (
            space::xray_hud_offset(measures.hands_position, measures.hands_orientation),
            item,
        )
    }
}

fn next_random(state: &mut u32) -> u32 {
    if *state == 0 {
        *state = 0x9E37_79B9;
    }
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn play_motion(
    hud: &mut PlayerHud,
    hands: Option<&mut Animator>,
    item: Option<&mut Animator>,
    seed: &mut u32,
) {
    let name = hud.motion().to_owned();
    let lead = hands.as_deref().or(item.as_deref());
    let Some(lead) = lead.filter(|_| !name.is_empty()) else {
        hud.set_motion_length(0.0);
        return;
    };
    let variants = PlayerHud::motion_variants(&name);
    let numbered: Vec<&String> = variants[1..]
        .iter()
        .filter(|variant| lead.motion_length(variant).is_some())
        .collect();
    let chosen = if numbered.is_empty() {
        &variants[0]
    } else {
        numbered[next_random(seed) as usize % numbered.len()]
    };
    let mut length = 0.0;
    match (hands, item) {
        (Some(hands), item) => {
            if hands.play(chosen) {
                length = hands.motion_length(chosen).unwrap_or(0.0);
            }
            let own = hud.item_motion();
            let item_motion = if own.is_empty() { chosen.as_str() } else { own };
            if let Some(item) = item
                && !item.play(item_motion)
            {
                let _ = item.play("idle");
                log_trace!("Noolith: the item has no {item_motion}: its idle");
            }
            log_trace!("Noolith: the hands play {chosen}, the item {item_motion}");
        }
        (None, Some(item)) => {
            if item.play(chosen) {
                length = item.motion_length(chosen).unwrap_or(0.0);
            }
        }
        (None, None) => {}
    }
    if length <= 0.0 && !hud.motion_loops() {
        log_debug!("Noolith: no hud motion {chosen}");
    }
    hud.set_motion_length(length);
}

fn arm_bones(skeleton: &Skeleton, left: bool) -> Vec<usize> {
    skeleton
        .names
        .iter()
        .enumerate()
        .filter_map(|(idx, name)| {
            let lower = name.to_ascii_lowercase();
            let matched = if left {
                lower.starts_with("l_") || lower.starts_with("bip01_l")
            } else {
                lower.starts_with("r_") || lower.starts_with("bip01_r")
            };
            matched.then_some(idx)
        })
        .collect()
}

fn hidden_bones(
    game: &PlayerGame,
    current: &HudItemDesc,
    skeleton: &Skeleton,
) -> Option<Vec<usize>> {
    let item = game.actor()?.borrow().active_item()?;
    let item = item.borrow();
    let ini = game.system_ini();
    let weapon = WeaponParams::get(ini, &item.section)?;
    if weapon.hud_section != current.section {
        return None;
    }
    let hidden = weapon
        .hud_addon_bones_with_grenade(ini, item.addons, item.grenade_ammo > 0)
        .into_iter()
        .filter(|(_, shown)| !shown)
        .filter_map(|(bone, _)| {
            let bone = bone.to_ascii_lowercase();
            skeleton.names.iter().position(|name| *name == bone)
        })
        .collect();
    Some(hidden)
}

fn spawn_hud_instance(
    model: &RuntimeModel,
    animator: Animator,
    place: Transform,
    hold_root: bool,
    hidden: &[usize],
    settings: &DrawSettings,
    ctx: &mut EngineContext,
) -> AnimatedInstance {
    models::spawn_runtime(
        model,
        animator,
        Placing {
            place,
            shadows: false,
            hold_root,
            hidden,
        },
        settings,
        ctx,
    )
}

/// First-person `[actor_hud]` hands, active weapon, secondary detector, and
/// muzzle flash state.
#[derive(Default)]
pub struct HandsState {
    loaded: Option<String>,
    showing: bool,
    wide: bool,
    played: Option<i32>,
    drawn_with: Option<DrawSettings>,
    arms: Option<AnimatedInstance>,
    item: Option<AnimatedInstance>,
    anchor_bone: Option<usize>,
    item_root_world: Transform,
    secondary_loaded: Option<String>,
    secondary_arms: Option<AnimatedInstance>,
    secondary_item: Option<AnimatedInstance>,
    secondary_anchor: Option<usize>,
    secondary_root_world: Transform,
    secondary_desc: Option<HudItemDesc>,
    hidden: Vec<usize>,
    random: u32,
    flash_light: Option<(Entity, f32)>,
    detector_light: Option<(Entity, f32)>,
}

impl HandsState {
    pub fn clear(&mut self, ctx: &mut EngineContext) {
        self.hide(ctx);
        if let Some((ent, _)) = self.flash_light.take() {
            ctx.world.despawn(ent);
        }
        if let Some((ent, _)) = self.detector_light.take() {
            ctx.world.despawn(ent);
        }
    }

    fn hide(&mut self, ctx: &mut EngineContext) {
        if let Some(arms) = self.arms.take() {
            arms.despawn(ctx);
        }
        if let Some(item) = self.item.take() {
            item.despawn(ctx);
        }
        self.hide_secondary(ctx);
        self.anchor_bone = None;
        self.showing = false;
        self.loaded = None;
        self.played = None;
    }

    fn hide_secondary(&mut self, ctx: &mut EngineContext) {
        if let Some(arms) = self.secondary_arms.take() {
            arms.despawn(ctx);
        }
        if let Some(item) = self.secondary_item.take() {
            item.despawn(ctx);
        }
        self.secondary_anchor = None;
        self.secondary_loaded = None;
        self.secondary_desc = None;
    }

    fn fire_point_world(
        desc: &HudItemDesc,
        gl_barrel: bool,
        item_inst: Option<&AnimatedInstance>,
        item_root: &Transform,
        cam_tf: &Transform,
    ) -> Vec3 {
        let (bone_name, point) = if gl_barrel && !desc.fire_bone2.is_empty() {
            (&desc.fire_bone2, desc.fire_point2)
        } else {
            (&desc.fire_bone, desc.fire_point)
        };
        let on_model = item_inst
            .filter(|_| !bone_name.is_empty())
            .and_then(|inst| inst.bone_world_transform(item_root, bone_name))
            .map(|btf| space::transform_point(&btf, space::from_xray_position(point)));
        match on_model {
            Some(drawn) => cam_tf.position + (drawn - cam_tf.position) / HANDS_NEAR,
            None => cam_tf.position + cam_tf.forward() * BARREL_FALLBACK,
        }
    }

    /// Synchronizes `[actor_hud]` models, advances hand & weapon motions,
    /// places them in front of `cam_tf`, updates muzzle/detector `PointLight`s,
    /// and returns any shot particle bursts to spawn.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn step(
        &mut self,
        dt: f32,
        paused: bool,
        game_dir: &Path,
        shell: &Shell,
        player_game: &PlayerGame,
        core: Option<&Core>,
        weapon_frame: &WeaponFrameOut,
        player_view_xray: [f32; 3],
        cam_tf: &Transform,
        vert_fov_deg: f32,
        viewport: (u32, u32),
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) -> Vec<ShotParticleBurst> {
        let mut bursts = Vec::new();

        if !paused {
            if let Some((ent, ref mut left)) = self.flash_light {
                *left -= dt;
                if *left <= 0.0 {
                    ctx.world.despawn(ent);
                    self.flash_light = None;
                }
            }
            if let Some((ent, ref mut left)) = self.detector_light {
                *left -= dt;
                if *left <= 0.0 {
                    ctx.world.despawn(ent);
                    self.detector_light = None;
                }
            }
        }

        let settings = draw_settings(shell);
        if self.drawn_with != Some(settings) {
            self.hide(ctx);
            self.drawn_with = Some(settings);
        }

        let aspect = (viewport.0.max(1) as f32) / (viewport.1.max(1) as f32);
        let wide = aspect > WIDE_SCREEN;
        let hud_scale = rules::hud_scale(vert_fov_deg.to_radians().max(0.1));
        let view_root = Transform {
            position: cam_tf.position,
            rotation: cam_tf.rotation,
            scale: Vec3::new(hud_scale, hud_scale, 1.0) * HANDS_NEAR,
        };

        let mut hud = player_game.hud().borrow_mut();
        let current: Option<Rc<HudItemDesc>> = hud.current().filter(|_| hud.visible()).cloned();
        let hidden_hud = !PlayerGame::weapon_shown(core) || weapon_frame.scope_shown;

        let Some(current) = current.filter(|_| !hidden_hud) else {
            if self.showing || self.loaded.is_some() {
                self.hide(ctx);
            }
            if hidden_hud && self.played != Some(hud.motion_serial()) {
                self.played = Some(hud.motion_serial());
                hud.set_motion_length(0.0);
            }
            return bursts;
        };

        let (mut in_view, on_anchor) = placing(&hud.measures(wide), current.monolithic);
        if !current.monolithic {
            let (aim_pos, aim_rot) = hud.aim_offset(wide);
            in_view = space::xray_aim_offset(aim_pos, aim_rot).mul_transform(&in_view);
        }
        let sway_dt = if paused { 0.0 } else { dt };
        let sway = hud.sway(player_view_xray, sway_dt);
        in_view = Transform::from_position(space::xray_view_offset(player_view_xray, sway))
            .mul_transform(&in_view);

        if self.loaded.as_deref() != Some(current.section.as_str()) {
            self.hide(ctx);
            self.loaded = Some(current.section.clone());
            self.wide = wide;

            let item_rm = runtime_models.get(game_dir, &current.visual, "hud model", ctx);
            let arms_rm = if current.monolithic {
                None
            } else if hud.hands_visual().is_empty() {
                log_warn!("Noolith: the game has no [actor_hud] hands model");
                None
            } else {
                let name = hud.hands_visual().to_owned();
                runtime_models.get(game_dir, &name, "hands model", ctx)
            };

            let Some(item_rm) = item_rm.filter(|_| current.monolithic || arms_rm.is_some()) else {
                self.played = Some(hud.motion_serial());
                hud.set_motion_length(0.0);
                return bursts;
            };

            let mut item_anim =
                Animator::new(item_rm.scene.skeleton.clone(), item_rm.scene.sets.clone());
            let mut arms_anim = arms_rm
                .as_deref()
                .map(|m| Animator::new(m.scene.skeleton.clone(), m.scene.sets.clone()));
            self.played = Some(hud.motion_serial());
            play_motion(
                &mut hud,
                arms_anim.as_mut(),
                Some(&mut item_anim),
                &mut self.random,
            );
            self.hidden =
                hidden_bones(player_game, &current, &item_rm.scene.skeleton).unwrap_or_default();

            let arms_world = view_root.mul_transform(&in_view);
            match (arms_rm, arms_anim) {
                (Some(arms_model), Some(arms_animator)) => {
                    let anchor = usize::try_from(current.attach_place)
                        .ok()
                        .and_then(|place| hud.anchors().get(place))
                        .and_then(|bone| {
                            let low = bone.to_ascii_lowercase();
                            let found = arms_model
                                .scene
                                .skeleton
                                .names
                                .iter()
                                .position(|n| *n == low);
                            if found.is_none() {
                                log_warn!(
                                    "Noolith: hands model {} has no bone {low} to hold {}",
                                    arms_model.scene.key,
                                    item_rm.scene.key
                                );
                            }
                            found
                        });
                    let arms_inst = spawn_hud_instance(
                        &arms_model,
                        arms_animator,
                        arms_world,
                        false,
                        &[],
                        &settings,
                        ctx,
                    );
                    let holder_world = anchor
                        .and_then(|idx| arms_inst.model_bones.get(idx).copied())
                        .map_or(arms_world, |b| arms_world.mul_transform(&b));
                    let item_world = holder_world.mul_transform(&on_anchor);
                    let item_inst = spawn_hud_instance(
                        &item_rm,
                        item_anim,
                        item_world,
                        true,
                        &self.hidden,
                        &settings,
                        ctx,
                    );
                    self.anchor_bone = anchor;
                    self.arms = Some(arms_inst);
                    self.item = Some(item_inst);
                    self.item_root_world = item_world;
                }
                _ => {
                    let item_inst = spawn_hud_instance(
                        &item_rm,
                        item_anim,
                        arms_world,
                        false,
                        &self.hidden,
                        &settings,
                        ctx,
                    );
                    self.item = Some(item_inst);
                    self.item_root_world = arms_world;
                }
            }
            self.showing = true;
        } else if !self.showing {
            if self.played != Some(hud.motion_serial()) {
                self.played = Some(hud.motion_serial());
                hud.set_motion_length(0.0);
            }
            return bursts;
        } else {
            self.wide = wide;
            if let Some(ref mut item_inst) = self.item
                && let Some(new_hidden) =
                    hidden_bones(player_game, &current, item_inst.animator.skeleton())
                        .filter(|h| *h != self.hidden)
            {
                item_inst.set_hidden(new_hidden.clone());
                self.hidden = new_hidden;
            }
            if self.played != Some(hud.motion_serial()) {
                let serial = hud.motion_serial();
                match (self.arms.as_mut(), self.item.as_mut()) {
                    (Some(a), Some(i)) => play_motion(
                        &mut hud,
                        Some(&mut a.animator),
                        Some(&mut i.animator),
                        &mut self.random,
                    ),
                    (None, Some(i)) => {
                        play_motion(&mut hud, None, Some(&mut i.animator), &mut self.random);
                    }
                    _ => {}
                }
                self.played = Some(serial);
            }
        }

        // Secondary left-hand detector alongside a one-handed weapon/bolt.
        self.sync_secondary_detector(
            game_dir,
            &settings,
            player_game,
            &mut hud,
            &current,
            wide,
            &view_root,
            paused,
            dt,
            runtime_models,
            ctx,
        );
        drop(hud);

        // Advance primary animations and refresh world poses around `view_root`.
        let anim_dt = if paused { 0.0 } else { dt };
        let arms_world = view_root.mul_transform(&in_view);
        if let Some(ref mut arms_inst) = self.arms {
            if anim_dt > 0.0 {
                arms_inst.animator.update(anim_dt);
            }
            arms_inst.refresh_pose_at(&arms_world, ctx);
        }
        let holder_world = match (&self.arms, self.anchor_bone) {
            (Some(arms_inst), Some(bone_idx)) => arms_inst
                .model_bones
                .get(bone_idx)
                .copied()
                .map_or(arms_world, |b| arms_world.mul_transform(&b)),
            _ => arms_world,
        };
        let item_world = if self.arms.is_some() {
            holder_world.mul_transform(&on_anchor)
        } else {
            arms_world
        };
        if let Some(ref mut item_inst) = self.item {
            if anim_dt > 0.0 {
                item_inst.animator.update(anim_dt);
            }
            item_inst.refresh_pose_at(&item_world, ctx);
        }
        self.item_root_world = item_world;

        // Detector LED flash & weapon shot particles + muzzle `PointLight`.
        if !paused && weapon_frame.detector_flash > 0.0 {
            let hud_ref = player_game.hud().borrow();
            let det_pair = hud_ref
                .current()
                .filter(|c| c.attach_place == 1)
                .map(|c| (c.as_ref(), self.item.as_ref(), &self.item_root_world))
                .or_else(|| {
                    self.secondary_desc
                        .as_ref()
                        .map(|c| (c, self.secondary_item.as_ref(), &self.secondary_root_world))
                });
            if let Some((det_desc, det_inst, det_root)) = det_pair {
                let det_at = Self::fire_point_world(det_desc, false, det_inst, det_root, cam_tf);
                if let Some((old, _)) = self.detector_light.take() {
                    ctx.world.despawn(old);
                }
                let lumens = lumens_of(0.6 * shell.settings.get("noolith.LampIntensity"), 0.35);
                let ent = ctx.spawn_point_light(
                    det_at,
                    PointLight {
                        color: Vec3::new(0.25, 1.0, 0.35),
                        intensity_lumens: lumens,
                        range_m: 0.35,
                        source_radius_m: 0.02,
                        cast_shadows: false,
                    },
                );
                self.detector_light = Some((ent, weapon_frame.detector_flash.clamp(0.03, 0.12)));
            }
        }

        if !paused && weapon_frame.shot {
            let muzzle = Self::fire_point_world(
                &current,
                weapon_frame.gl_shot,
                self.item.as_ref(),
                &self.item_root_world,
                cam_tf,
            );
            let fwd_tf = space::transform_looking_to(muzzle, cam_tf.forward(), cam_tf.up());
            for effect in [&weapon_frame.flame_particles, &weapon_frame.smoke_particles] {
                if !effect.is_empty() {
                    bursts.push(ShotParticleBurst {
                        effect: effect.clone(),
                        transform: fwd_tf,
                    });
                }
            }
            if !weapon_frame.shell_particles.is_empty()
                && !current.shell_bone.is_empty()
                && let Some(drawn) = self
                    .item
                    .as_ref()
                    .and_then(|inst| {
                        inst.bone_world_transform(&self.item_root_world, &current.shell_bone)
                    })
                    .map(|btf| {
                        space::transform_point(&btf, space::from_xray_position(current.shell_point))
                    })
            {
                let shell_at = cam_tf.position + (drawn - cam_tf.position) / HANDS_NEAR;
                let eject_tf = space::transform_looking_to(shell_at, cam_tf.right(), cam_tf.up());
                bursts.push(ShotParticleBurst {
                    effect: weapon_frame.shell_particles.clone(),
                    transform: eject_tf,
                });
            }

            if weapon_frame.light && weapon_frame.light_time > 0.0 && weapon_frame.light_range > 0.0
            {
                if let Some((old, _)) = self.flash_light.take() {
                    ctx.world.despawn(old);
                }
                let brightest = weapon_frame.light_color.into_iter().fold(0.0f32, f32::max);
                if brightest > 1e-4 {
                    let color = Vec3::new(
                        weapon_frame.light_color[0] / brightest,
                        weapon_frame.light_color[1] / brightest,
                        weapon_frame.light_color[2] / brightest,
                    );
                    let lumens = lumens_of(
                        brightest * shell.settings.get("noolith.LampIntensity"),
                        weapon_frame.light_range,
                    );
                    let flash_pos = muzzle + cam_tf.forward() * FLASH_AHEAD;
                    let ent = ctx.spawn_point_light(
                        flash_pos,
                        PointLight {
                            color,
                            intensity_lumens: lumens,
                            range_m: weapon_frame.light_range,
                            source_radius_m: 0.04,
                            cast_shadows: false,
                        },
                    );
                    self.flash_light = Some((ent, weapon_frame.light_time));
                }
            }
        }

        bursts
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_secondary_detector(
        &mut self,
        game_dir: &Path,
        settings: &DrawSettings,
        player_game: &PlayerGame,
        hud: &mut PlayerHud,
        current: &HudItemDesc,
        wide: bool,
        view_root: &Transform,
        paused: bool,
        dt: f32,
        runtime_models: &mut RuntimeModels,
        ctx: &mut EngineContext,
    ) {
        let wanted = (!current.monolithic && current.attach_place == 0)
            .then(|| {
                let actor = player_game.actor()?;
                let a = actor.borrow();
                if !a.detector_active {
                    return None;
                }
                let det = a.inventory.item_from_slot(DETECTOR_SLOT)?;
                let sec = det.borrow().section.clone();
                drop(a);
                hud.describe_item(&sec)
            })
            .flatten();

        let Some(det_desc) = wanted else {
            if self.secondary_loaded.is_some() {
                self.hide_secondary(ctx);
                if let Some(ref mut primary_arms) = self.arms {
                    primary_arms.set_hidden(Vec::new());
                }
            }
            return;
        };

        let (sec_in_view, sec_on_anchor) = placing(&det_desc.measures[usize::from(wide)], false);
        let sec_arms_world = view_root.mul_transform(&sec_in_view);

        if self.secondary_loaded.as_deref() != Some(det_desc.section.as_str()) {
            self.hide_secondary(ctx);
            let hands_name = hud.hands_visual().to_owned();
            if hands_name.is_empty() {
                return;
            }
            let det_rm = runtime_models.get(game_dir, &det_desc.visual, "hud model", ctx);
            let arms_rm = runtime_models.get(game_dir, &hands_name, "hands model", ctx);
            let (Some(det_rm), Some(arms_rm)) = (det_rm, arms_rm) else {
                return;
            };
            let mut arms_anim =
                Animator::new(arms_rm.scene.skeleton.clone(), arms_rm.scene.sets.clone());
            let mut det_anim =
                Animator::new(det_rm.scene.skeleton.clone(), det_rm.scene.sets.clone());
            let idle_key = if wide && det_desc.anim("anm_idle_16x9").is_some() {
                "anm_idle_16x9"
            } else {
                "anm_idle"
            };
            if let Some(anim_name) = det_desc.anim(idle_key) {
                let _ = arms_anim.play(anim_name);
                let item_name = det_desc.item_anim(idle_key).unwrap_or(anim_name);
                if !det_anim.play(item_name) {
                    let _ = det_anim.play("idle");
                }
            } else {
                let _ = det_anim.play("idle");
            }
            let anchor = usize::try_from(det_desc.attach_place)
                .ok()
                .and_then(|place| hud.anchors().get(place))
                .and_then(|bone| {
                    let low = bone.to_ascii_lowercase();
                    arms_rm
                        .scene
                        .skeleton
                        .names
                        .iter()
                        .position(|name| *name == low)
                });
            let hide_right = arm_bones(&arms_rm.scene.skeleton, false);
            let sec_arms_inst = spawn_hud_instance(
                &arms_rm,
                arms_anim,
                sec_arms_world,
                false,
                &hide_right,
                settings,
                ctx,
            );
            let sec_holder = anchor
                .and_then(|idx| sec_arms_inst.model_bones.get(idx).copied())
                .map_or(sec_arms_world, |b| sec_arms_world.mul_transform(&b));
            let sec_item_world = sec_holder.mul_transform(&sec_on_anchor);
            let sec_item_inst =
                spawn_hud_instance(&det_rm, det_anim, sec_item_world, true, &[], settings, ctx);
            self.secondary_loaded = Some(det_desc.section.clone());
            self.secondary_anchor = anchor;
            self.secondary_arms = Some(sec_arms_inst);
            self.secondary_item = Some(sec_item_inst);
            self.secondary_root_world = sec_item_world;
            self.secondary_desc = Some((*det_desc).clone());
        } else {
            let anim_dt = if paused { 0.0 } else { dt };
            if let Some(ref mut sa) = self.secondary_arms {
                if anim_dt > 0.0 {
                    sa.animator.update(anim_dt);
                }
                sa.refresh_pose_at(&sec_arms_world, ctx);
            }
            let sec_holder = match (&self.secondary_arms, self.secondary_anchor) {
                (Some(sa), Some(idx)) => sa
                    .model_bones
                    .get(idx)
                    .copied()
                    .map_or(sec_arms_world, |b| sec_arms_world.mul_transform(&b)),
                _ => sec_arms_world,
            };
            let sec_item_world = sec_holder.mul_transform(&sec_on_anchor);
            if let Some(ref mut si) = self.secondary_item {
                if anim_dt > 0.0 {
                    si.animator.update(anim_dt);
                }
                si.refresh_pose_at(&sec_item_world, ctx);
            }
            self.secondary_root_world = sec_item_world;
        }

        if let Some(ref mut primary_arms) = self.arms {
            let hide_left = arm_bones(primary_arms.animator.skeleton(), true);
            if primary_arms.hidden != hide_left {
                primary_arms.set_hidden(hide_left);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_offset_and_monolithic_placing_match_xray_axes() {
        let offset = space::xray_hud_offset([0.2, -0.1, 0.4], [0.0; 3]);
        assert!((offset.position - Vec3::new(0.2, -0.1, -0.4)).length() < 1e-5);

        let turned = space::xray_hud_offset([0.0; 3], [90.0, 0.0, 0.0]);
        let ahead = turned.rotation * Vec3::NEG_Z;
        assert!((ahead - Vec3::NEG_X).length() < 1e-4, "{ahead:?}");

        let pitched = space::xray_hud_offset([0.0; 3], [0.0, 90.0, 0.0]);
        let up_ahead = pitched.rotation * Vec3::NEG_Z;
        assert!((up_ahead - Vec3::Y).length() < 1e-4, "{up_ahead:?}");

        let measures = HudMeasures {
            hands_position: [0.1, 0.0, 0.0],
            hands_orientation: [0.0; 3],
            item_position: [0.0, 0.2, 0.0],
            item_orientation: [0.0; 3],
            ..HudMeasures::default()
        };
        let (in_view, on_anchor) = placing(&measures, false);
        assert!((in_view.position - Vec3::new(0.1, 0.0, 0.0)).length() < 1e-5);
        assert!((on_anchor.position - Vec3::new(0.0, 0.2, 0.0)).length() < 1e-5);

        let (mono_view, mono_anchor) = placing(&measures, true);
        assert!((mono_view.position - Vec3::new(0.0, 0.2, 0.0)).length() < 1e-5);
        assert_eq!(mono_anchor, Transform::IDENTITY);
    }

    #[test]
    fn random_variant_generator_advances_nonzero() {
        let mut seed = 0;
        let a = next_random(&mut seed);
        let b = next_random(&mut seed);
        assert!(a != 0 && b != 0 && a != b);
    }
}
