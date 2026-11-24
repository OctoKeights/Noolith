//! The player's hands and the item in them, as X-Ray's `player_hud` shows
//! them: the hands' model of `[actor_hud]` in front of the view at the item's
//! `hands_position` and `hands_orientation`, the item's hud model on the
//! hands' anchor bone at its `item_position` and `item_orientation` (or, for
//! Shadow of Chernobyl's models with the hands in them, the whole model in
//! front of the view), both playing the motion the game's hud names: taken
//! out, idle, the shot, the reload, put away. The port of
//! `UNoolithPlayerHudComponent` (NoolithPlayerHud.cpp, on the `unreal-last`
//! branch).
//!
//! What to show and when is the core's (`noolith_data::game::player_hud`,
//! through the player's game in game.rs). This module loads the models,
//! places them and plays the motions, and tells the hud how long each runs.
//!
//! Two things are X-Ray's (`attachable_hud_item::play_anim`) and not as
//! Unreal's front end had them. The hands play from their own animation sets
//! alone: Unreal added the item's to them, so a motion both have (the shot's)
//! was looked up in the item's, which moves none of the hands' bones. And the
//! item plays the hands' motion if it has one of that name, or else its
//! "idle", with its root bone held where the hand's anchor is.
//!
//! The models are read when a weapon is first taken out, on the frame it is
//! (as Unreal's were), and kept while the level is played. Solari can't trace
//! skinned meshes, so the hands cast no shadow; nor did Unreal's.
//!
//! X-Ray draws the hands with a field of view of their own (`psHUD_FOV`),
//! which Unreal's front end left out: its hands were small and far. Here
//! they are drawn as X-Ray's are (see `follow_view`), and as X-Ray's are
//! they're in front of a wall the player stands against.
//!
//! Still to come: the muzzle's flame, smoke and shells (with the particles,
//! stage 8), and the hands' sway.

use std::rc::Rc;

use bevy::prelude::*;

use noolith_data::game::items::DETECTOR_SLOT;
use noolith_data::game::player_hud::{HudItemDesc, HudMeasures, PlayerHud};
use noolith_data::game::weapon::WeaponParams;
use noolith_game::animation::{Animator, Skeleton};
use noolith_game::player as rules;
use noolith_script::player::PlayerGame;

use crate::game::{Game, GameFrame, WeaponFrame};
use crate::level::{self, LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{DrawSettings, MaterialAssets};
use crate::models::{
    self, AnimatedModel, Animates, ModelAssets, Placing, RuntimeModel, RuntimeModels,
};
use crate::particles::PlayParticles;
use crate::player::{Player, follow_player};
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::{AppState, space};

/// A screen wider than this is X-Ray's wide screen (`UICore::is_widescreen`:
/// anything wider than 4:3), with the measures made for it.
const WIDE_SCREEN: f32 = 1.4;

/// How much smaller and nearer the hands are drawn, the eye where it is
/// (see `follow_view`). A weapon reaches about a metre ahead in its hud
/// place: a fifth of that is within the player's capsule (35 cm round the
/// eye), which a wall can't come into.
pub const HANDS_NEAR: f32 = 0.2;

/// What is in the player's hands on screen.
#[derive(Resource, Default)]
struct Hands {
    /// The hud section of the item whose models are on.
    loaded: Option<String>,
    /// Whether they could be put on.
    showing: bool,
    /// The screen's shape they are placed for.
    wide: bool,
    /// The hud's motion they play.
    played: Option<i32>,
    /// What they were drawn with: they are made again when it changes.
    drawn_with: Option<DrawSettings>,
    /// What follows the view, with the hands (or a model with the hands in
    /// it) below it.
    view: Option<Entity>,
    hands: Option<Entity>,
    item: Option<Entity>,
    /// Secondary left-hand detector shown alongside a one-handed item.
    secondary_loaded: Option<String>,
    secondary_hands: Option<Entity>,
    secondary_item: Option<Entity>,
    secondary_desc: Option<HudItemDesc>,
    /// The item's bones that aren't shown: the addons it hasn't on.
    hidden: Vec<usize>,
    /// For picking one of a motion's variants.
    random: u32,
}

/// Follows the view, as wide and as tall as X-Ray's own field of view for
/// the hands makes them.
#[derive(Component)]
struct InView;

pub struct HandsPlugin;

impl Plugin for HandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hands>()
            .add_systems(
                Update,
                sync_hands
                    .after(GameFrame)
                    .before(Animates)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                Update,
                (shot_particles, flash)
                    .after(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                PostUpdate,
                follow_view
                    .after(follow_player)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnExit(AppState::Playing), |mut hands: ResMut<Hands>| {
                // Their entities go with the level.
                *hands = Hands::default();
            });
    }
}

/// Where the hands and the item go for the screen's shape: the hands (or a
/// model with the hands in it) from the camera, and the item from the bone
/// that holds it.
fn placing(measures: &HudMeasures, monolithic: bool) -> (Transform, Transform) {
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

/// A step of a small random sequence (xorshift), for the motions' variants.
fn random(state: &mut u32) -> u32 {
    if *state == 0 {
        *state = 0x9E37_79B9;
    }
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

/// Starts the hud's motion on the hands and the item, and tells the hud how
/// long it runs (`PlayMotion`). The numbered variants are played when the
/// model has them, one at random, or else the name itself
/// (`player_hud_motion_container::load`).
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
        numbered[random(seed) as usize % numbered.len()]
    };
    let mut length = 0.0;
    match (hands, item) {
        (Some(hands), item) => {
            if hands.play(chosen) {
                length = hands.motion_length(chosen).unwrap_or(0.0);
            }
            // The item's own motion where the hud line names one, else its
            // motion of the hands' name, or else its idle.
            let own = hud.item_motion();
            let item_motion = if own.is_empty() { chosen.as_str() } else { own };
            if let Some(item) = item
                && !item.play(item_motion)
            {
                item.play("idle");
                trace!("Noolith: the item has no {item_motion}: its idle");
            }
            trace!("Noolith: the hands play {chosen}, the item {item_motion}");
        }
        (None, Some(item)) => {
            if item.play(chosen) {
                length = item.motion_length(chosen).unwrap_or(0.0);
            }
        }
        (None, None) => {}
    }
    if length <= 0.0 && !hud.motion_loops() {
        debug!("Noolith: no hud motion {chosen}");
    }
    hud.set_motion_length(length);
}

/// The assets the hands' models become.
impl Hands {
    /// Takes the models off (`Hide`).
    fn hide(&mut self, commands: &mut Commands) {
        if let Some(view) = self.view.take() {
            commands.entity(view).despawn();
        }
        (self.hands, self.item) = (None, None);
        (self.secondary_hands, self.secondary_item) = (None, None);
        self.secondary_loaded = None;
        self.secondary_desc = None;
        self.showing = false;
        self.loaded = None;
        self.played = None;
    }

    fn hide_secondary(&mut self, commands: &mut Commands) {
        if let Some(sec_hands) = self.secondary_hands.take() {
            commands.entity(sec_hands).despawn();
        }
        self.secondary_item = None;
        self.secondary_loaded = None;
        self.secondary_desc = None;
    }
}

fn arm_bones(skeleton: &Skeleton, left: bool) -> Vec<usize> {
    skeleton
        .names
        .iter()
        .enumerate()
        .filter_map(|(idx, name)| {
            let lower = name.to_lowercase();
            let matched = if left {
                lower.starts_with("l_") || lower.starts_with("bip01_l")
            } else {
                lower.starts_with("r_") || lower.starts_with("bip01_r")
            };
            matched.then_some(idx)
        })
        .collect()
}

/// The bones of the item's model that aren't shown: those of the addons the
/// weapon in hand hasn't on (`CWeapon::UpdateHUDAddonsVisibility`). `None`
/// while the item on screen isn't the one in hand (one being put away keeps
/// what it showed), or isn't a weapon.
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
            let bone = bone.to_lowercase();
            skeleton.names.iter().position(|name| *name == bone)
        })
        .collect();
    Some(hidden)
}

/// Spawns a model of the hands' with its animator, already in its motion,
/// casting no shadow (nor did Unreal's). Returns it and its bones.
#[allow(clippy::too_many_arguments)]
fn spawn_model(
    commands: &mut Commands,
    model: &RuntimeModel,
    animator: Animator,
    place: Transform,
    hold_root: bool,
    hidden: &[usize],
    settings: &DrawSettings,
    materials: &mut MaterialAssets,
) -> (Entity, Vec<Entity>) {
    let placing = Placing {
        place,
        shadows: false,
        hold_root,
        hidden,
    };
    models::spawn_runtime(commands, model, animator, placing, settings, materials)
}

/// A frame of the hands (`Sync`): what the game's hud holds is shown, its
/// new motion started, and the placing kept for the screen's shape.
#[allow(clippy::too_many_arguments)]
fn sync_hands(
    mut commands: Commands,
    game: Option<NonSend<Game>>,
    scripts: Option<NonSend<Scripts>>,
    frame: Res<WeaponFrame>,
    choice: Res<LevelChoice>,
    shell: Res<Shell>,
    rendering: Res<Rendering>,
    mut hands: ResMut<Hands>,
    mut assets: ModelAssets,
    mut library: ResMut<RuntimeModels>,
    cameras: Query<&Projection, (With<Camera3d>, With<LevelPart>)>,
    mut animated: Query<&mut AnimatedModel>,
    mut placed: Query<&mut Transform, Without<Player>>,
    (time, players): (Res<Time>, Query<&Player>),
) {
    let Some(game) = game else { return };
    let core = scripts.as_deref().map(|scripts| scripts.engine.core());
    let hands = &mut *hands;
    let mut hud = game.player.hud().borrow_mut();
    let current: Option<Rc<HudItemDesc>> = hud.current().filter(|_| hud.visible()).cloned();
    // level.show_weapon(false) is a scene the scripts play without the hands,
    // and the scope's picture over the screen hides them too
    // (CWeapon::need_renderable). Their motions still run their course.
    let hidden = !PlayerGame::weapon_shown(core) || frame.0.scope_shown;
    let settings = level::draw_settings(&shell, *rendering);
    if hands.drawn_with != Some(settings) {
        // Drawn another way now: made again with the level's new materials.
        hands.hide(&mut commands);
        hands.drawn_with = Some(settings);
    }
    let Some(current) = current.filter(|_| !hidden) else {
        if hands.showing || hands.loaded.is_some() {
            hands.hide(&mut commands);
        }
        if hidden && hands.played != Some(hud.motion_serial()) {
            hands.played = Some(hud.motion_serial());
            hud.set_motion_length(0.0);
        }
        return;
    };
    let wide = cameras
        .iter()
        .find_map(|projection| match projection {
            Projection::Perspective(perspective) => Some(perspective.aspect_ratio > WIDE_SCREEN),
            _ => None,
        })
        .unwrap_or(true);
    let (in_view, on_anchor) = placing(&hud.measures(wide), current.monolithic);
    // Aiming brings the hands up, so that the sights come to the eye
    // (`CWeapon::UpdateHudAdditonal`: the view, then the move to aim, then
    // the hands' own place).
    let in_view = if current.monolithic {
        in_view
    } else {
        let (position, rotation) = hud.aim_offset(wide);
        space::xray_aim_offset(position, rotation) * in_view
    };
    // Before both, the sway: the view's place moved as the hands lag behind
    // its turns (`update_inertion`), along the view's own axes.
    let in_view = match players.single() {
        Ok(player) => {
            let sway = hud.sway(player.rules.view(), time.delta_secs());
            Transform::from_translation(space::xray_view_offset(player.rules.view(), sway))
                * in_view
        }
        Err(_) => in_view,
    };

    if hands.loaded.as_deref() != Some(current.section.as_str()) {
        hands.hide(&mut commands);
        hands.loaded = Some(current.section.clone());
        hands.wide = wide;
        // The item's model, and the hands' unless they are part of it.
        let game_dir = &choice.game_dir;
        let item = library.get(game_dir, &current.visual, "hud model", &mut assets);
        let arms = if current.monolithic {
            None
        } else if hud.hands_visual().is_empty() {
            warn!("Noolith: the game has no [actor_hud] hands model");
            None
        } else {
            let name = hud.hands_visual().to_owned();
            library.get(game_dir, &name, "hands model", &mut assets)
        };
        let Some(item) = item.filter(|_| current.monolithic || arms.is_some()) else {
            // The models couldn't be read: the motions still run their course
            // in the game's hud.
            hands.played = Some(hud.motion_serial());
            hud.set_motion_length(0.0);
            return;
        };
        let animator = |model: &RuntimeModel| {
            Animator::new(model.scene.skeleton.clone(), model.scene.sets.clone())
        };
        let mut item_animator = animator(&item);
        let mut arms_animator = arms.as_deref().map(animator);
        hands.played = Some(hud.motion_serial());
        play_motion(
            &mut hud,
            arms_animator.as_mut(),
            Some(&mut item_animator),
            &mut hands.random,
        );
        hands.hidden =
            hidden_bones(&game.player, &current, &item.scene.skeleton).unwrap_or_default();
        let materials = &mut assets.materials;
        let view = commands
            .spawn((
                InView,
                Transform::IDENTITY,
                Visibility::default(),
                DespawnOnExit(AppState::Playing),
            ))
            .id();
        hands.view = Some(view);
        match (arms, arms_animator) {
            (Some(arms), Some(arms_animator)) => {
                // The item hangs on the hands' anchor bone (ancor_N) for its
                // attach place.
                let anchor = usize::try_from(current.attach_place)
                    .ok()
                    .and_then(|place| hud.anchors().get(place))
                    .and_then(|bone| {
                        let bone = bone.to_lowercase();
                        let found = arms
                            .scene
                            .skeleton
                            .names
                            .iter()
                            .position(|name| *name == bone);
                        if found.is_none() {
                            warn!(
                                "Noolith: hands model {} has no bone {bone} to hold {}",
                                arms.scene.key, item.scene.key
                            );
                        }
                        found
                    });
                let (arms_entity, joints) = spawn_model(
                    &mut commands,
                    &arms,
                    arms_animator,
                    in_view,
                    false,
                    &[],
                    &settings,
                    materials,
                );
                commands.entity(view).add_child(arms_entity);
                let (item_entity, _) = spawn_model(
                    &mut commands,
                    &item,
                    item_animator,
                    on_anchor,
                    true,
                    &hands.hidden,
                    &settings,
                    materials,
                );
                let holder = anchor.map_or(arms_entity, |bone| joints[bone]);
                commands.entity(holder).add_child(item_entity);
                hands.hands = Some(arms_entity);
                hands.item = Some(item_entity);
            }
            _ => {
                // The hands are part of the model: it sits in front of the
                // camera by itself.
                let (item_entity, _) = spawn_model(
                    &mut commands,
                    &item,
                    item_animator,
                    in_view,
                    false,
                    &hands.hidden,
                    &settings,
                    materials,
                );
                commands.entity(view).add_child(item_entity);
                hands.item = Some(item_entity);
            }
        }
        hands.showing = true;
        sync_secondary_detector(
            &mut commands,
            &game.player,
            &mut hud,
            &current,
            wide,
            &choice.game_dir,
            &settings,
            hands,
            &mut library,
            &mut assets,
            &mut animated,
            &mut placed,
        );
        return;
    }
    if !hands.showing {
        if hands.played != Some(hud.motion_serial()) {
            hands.played = Some(hud.motion_serial());
            hud.set_motion_length(0.0);
        }
        return;
    }
    // Where they are now: the hands move as they come up to aim, and both
    // are placed anew when the screen's shape changes.
    let root = hands.hands.or(hands.item);
    if let Some(mut place) = root.and_then(|root| placed.get_mut(root).ok())
        && *place != in_view
    {
        *place = in_view;
    }
    if wide != hands.wide {
        hands.wide = wide;
        if let Some(mut place) = hands
            .item
            .filter(|_| hands.hands.is_some())
            .and_then(|item| placed.get_mut(item).ok())
        {
            *place = on_anchor;
        }
    }
    // An addon put on or taken off shows at once.
    if let Some(mut model) = hands.item.and_then(|item| animated.get_mut(item).ok())
        && let Some(hidden) = hidden_bones(&game.player, &current, model.animator.skeleton())
            .filter(|hidden| *hidden != hands.hidden)
    {
        model.set_hidden(hidden.clone());
        hands.hidden = hidden;
    }
    if hands.played != Some(hud.motion_serial()) {
        let serial = hud.motion_serial();
        let seed = &mut hands.random;
        let started = match (hands.hands, hands.item) {
            (Some(arms), Some(item)) => animated.get_many_mut([arms, item]).ok().map(|models| {
                let [mut arms, mut item] = models;
                play_motion(
                    &mut hud,
                    Some(&mut arms.animator),
                    Some(&mut item.animator),
                    seed,
                );
            }),
            (None, Some(item)) => animated.get_mut(item).ok().map(|mut item| {
                play_motion(&mut hud, None, Some(&mut item.animator), seed);
            }),
            _ => None,
        };
        // The models were spawned by commands: they are there a frame later.
        if started.is_some() {
            hands.played = Some(serial);
        }
    }
    sync_secondary_detector(
        &mut commands,
        &game.player,
        &mut hud,
        &current,
        wide,
        &choice.game_dir,
        &settings,
        hands,
        &mut library,
        &mut assets,
        &mut animated,
        &mut placed,
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_secondary_detector(
    commands: &mut Commands,
    player: &PlayerGame,
    hud: &mut PlayerHud,
    current: &HudItemDesc,
    wide: bool,
    game_dir: &std::path::Path,
    settings: &DrawSettings,
    hands: &mut Hands,
    library: &mut RuntimeModels,
    assets: &mut ModelAssets,
    animated: &mut Query<&mut AnimatedModel>,
    placed: &mut Query<&mut Transform, Without<Player>>,
) {
    let wanted = (!current.monolithic && current.attach_place == 0)
        .then(|| {
            let actor = player.actor()?;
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
        if hands.secondary_loaded.is_some() {
            hands.hide_secondary(commands);
            if let Some(mut primary) = hands.hands.and_then(|e| animated.get_mut(e).ok()) {
                primary.set_hidden(Vec::new());
            }
        }
        return;
    };

    let Some(view) = hands.view else {
        return;
    };
    let (sec_in_view, sec_on_anchor) = placing(&det_desc.measures[usize::from(wide)], false);

    if hands.secondary_loaded.as_deref() != Some(det_desc.section.as_str()) {
        hands.hide_secondary(commands);
        let hands_name = hud.hands_visual().to_owned();
        if hands_name.is_empty() {
            return;
        }
        let det_model = library.get(game_dir, &det_desc.visual, "hud model", assets);
        let arms = library.get(game_dir, &hands_name, "hands model", assets);
        let (Some(det_model), Some(arms)) = (det_model, arms) else {
            return;
        };
        let mut arms_anim = Animator::new(arms.scene.skeleton.clone(), arms.scene.sets.clone());
        let mut det_anim = Animator::new(
            det_model.scene.skeleton.clone(),
            det_model.scene.sets.clone(),
        );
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
                let bone = bone.to_lowercase();
                arms.scene
                    .skeleton
                    .names
                    .iter()
                    .position(|name| *name == bone)
            });
        let hide_right = arm_bones(&arms.scene.skeleton, false);
        let materials = &mut assets.materials;
        let (sec_arms, joints) = spawn_model(
            commands,
            &arms,
            arms_anim,
            sec_in_view,
            false,
            &hide_right,
            settings,
            materials,
        );
        commands.entity(view).add_child(sec_arms);
        let (sec_item, _) = spawn_model(
            commands,
            &det_model,
            det_anim,
            sec_on_anchor,
            true,
            &[],
            settings,
            materials,
        );
        let holder = anchor.map_or(sec_arms, |bone| joints[bone]);
        commands.entity(holder).add_child(sec_item);
        hands.secondary_loaded = Some(det_desc.section.clone());
        hands.secondary_hands = Some(sec_arms);
        hands.secondary_item = Some(sec_item);
        hands.secondary_desc = Some((*det_desc).clone());
    } else if let Some(mut place) = hands
        .secondary_hands
        .and_then(|sec| placed.get_mut(sec).ok())
        && *place != sec_in_view
    {
        *place = sec_in_view;
    }

    if let Some(mut primary) = hands.hands.and_then(|e| animated.get_mut(e).ok()) {
        let hide_left = arm_bones(primary.animator.skeleton(), true);
        primary.set_hidden(hide_left);
    }
}

/// The shot's flash of light, for as long as it lasts (s).
#[derive(Component)]
struct Flash {
    left: f32,
}

/// Short LED pulse emitted by a detector when it beeps.
#[derive(Component)]
struct DetectorFlash {
    left: f32,
}

/// How far past the barrel's end the flash is (m), as Unreal had it.
const FLASH_AHEAD: f32 = 0.2;
/// Where the barrel's end is taken to be without the hands' model: this far
/// ahead of the eye (m).
const BARREL: f32 = 0.6;

/// Where the barrel's end is in the level: the item's fire bone and point
/// (X-Ray's metres in the bone's frame), seen where the hands are drawn, or
/// in front of the eye. The hands are drawn small and near (`HANDS_NEAR`),
/// so the point on screen is as far again from the eye.
fn fire_point_for(
    current: &HudItemDesc,
    gl_barrel: bool,
    item: Option<&AnimatedModel>,
    bones: &Query<&GlobalTransform>,
    eye: &Transform,
) -> Vec3 {
    let (bone_name, point) = if gl_barrel && !current.fire_bone2.is_empty() {
        (&current.fire_bone2, current.fire_point2)
    } else {
        (&current.fire_bone, current.fire_point)
    };
    let on_model = item
        .filter(|_| !bone_name.is_empty())
        .and_then(|item| item.joint(bone_name))
        .and_then(|bone| bones.get(bone).ok())
        .map(|bone| bone.transform_point(space::from_xray_position(point)));
    match on_model {
        Some(drawn) => eye.translation + (drawn - eye.translation) / HANDS_NEAR,
        None => eye.translation + *eye.forward() * BARREL,
    }
}

fn fire_point(
    current: &HudItemDesc,
    item: Option<&AnimatedModel>,
    bones: &Query<&GlobalTransform>,
    eye: &Transform,
) -> Vec3 {
    fire_point_for(current, false, item, bones, eye)
}

/// Spawns muzzle flame, smoke and ejected shell particles when the weapon in
/// hand fires (`UNoolithPlayerHudComponent::ShowShot`, `NoolithPlayerHud.cpp`).
fn shot_particles(
    game: Option<NonSend<Game>>,
    frame: Res<WeaponFrame>,
    hands: Res<Hands>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    models: Query<&AnimatedModel>,
    bones: Query<&GlobalTransform>,
    mut particles: MessageWriter<PlayParticles>,
) {
    let out = &frame.0;
    if !out.shot {
        return;
    }
    let (Some(game), Some(eye)) = (game, cameras.iter().next()) else {
        return;
    };
    let hud = game.player.hud().borrow();
    let Some(current) = hud.current() else {
        return;
    };
    let item = hands.item.and_then(|item| models.get(item).ok());
    let muzzle = fire_point_for(current, out.gl_shot, item, &bones, eye);
    let forward = Transform::from_translation(muzzle).looking_to(*eye.forward(), *eye.up());
    for effect in [&out.flame_particles, &out.smoke_particles] {
        if !effect.is_empty() {
            particles.write(PlayParticles::at(effect, forward));
        }
    }
    if !out.shell_particles.is_empty()
        && !current.shell_bone.is_empty()
        && let Some(drawn) = item
            .and_then(|item| item.joint(&current.shell_bone))
            .and_then(|bone| bones.get(bone).ok())
            .map(|bone| bone.transform_point(space::from_xray_position(current.shell_point)))
    {
        let shell_at = eye.translation + (drawn - eye.translation) / HANDS_NEAR;
        let eject = Transform::from_translation(shell_at).looking_to(*eye.right(), *eye.up());
        particles.write(PlayParticles::at(&out.shell_particles, eject));
    }
}

/// The weapon's flash of light when it fires (`CShootingObject::Light_Start`
/// and `UpdateLight`): its `light_color` out to its `light_range`, for its
/// `light_time`, just past the barrel's end. A point light under Bevy's own
/// lighting; under Solari, which has none, a glowing ball, traced and not
/// drawn, as the lamps'.
#[allow(clippy::too_many_arguments)]
fn flash(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<NonSend<Game>>,
    frame: Res<WeaponFrame>,
    rendering: Res<Rendering>,
    shell: Res<Shell>,
    hands: Res<Hands>,
    cameras: Query<&Transform, (With<Camera3d>, With<LevelPart>)>,
    models: Query<&AnimatedModel>,
    bones: Query<&GlobalTransform>,
    mut flashes: Query<(Entity, &mut Flash)>,
    mut det_flashes: Query<(Entity, &mut DetectorFlash)>,
    unit_ball: Option<Res<crate::lamps::UnitBall>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, mut flash) in &mut flashes {
        flash.left -= time.delta_secs();
        if flash.left <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut flash) in &mut det_flashes {
        flash.left -= time.delta_secs();
        if flash.left <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
    let out = &frame.0;
    let (Some(game), Some(eye)) = (game, cameras.iter().next()) else {
        return;
    };
    if out.detector_flash > 0.0 && rendering.raster {
        let hud_ref = game.player.hud().borrow();
        let det_pair = hud_ref
            .current()
            .filter(|c| c.attach_place == 1)
            .map(|c| (c.as_ref(), hands.item))
            .or_else(|| {
                hands
                    .secondary_desc
                    .as_ref()
                    .map(|c| (c, hands.secondary_item))
            });
        if let Some((det_desc, det_ent)) = det_pair {
            let det_model = det_ent.and_then(|e| models.get(e).ok());
            let det_at = fire_point(det_desc, det_model, &bones, eye);
            for (entity, _) in &det_flashes {
                commands.entity(entity).despawn();
            }
            let lumens =
                crate::lamps::lumens_of(0.6 * shell.settings.get("noolith.LampIntensity"), 0.35);
            commands.spawn((
                PointLight {
                    color: Color::linear_rgb(0.25, 1.0, 0.35),
                    intensity: lumens,
                    range: 0.35,
                    radius: 0.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(det_at),
                DetectorFlash {
                    left: out.detector_flash.clamp(0.03, 0.12),
                },
                DespawnOnExit(AppState::Playing),
            ));
        }
    }
    if !(out.shot && out.light && out.light_time > 0.0 && out.light_range > 0.0) {
        return;
    }
    let hud = game.player.hud().borrow();
    let Some(current) = hud.current() else { return };
    let item = hands.item.and_then(|item| models.get(item).ok());
    let at = fire_point(current, item, &bones, eye) + *eye.forward() * FLASH_AHEAD;
    trace!(
        "Noolith: the shot's flash {} from the eye",
        eye.rotation.inverse() * (at - eye.translation)
    );
    // One flash at a time: a new shot's takes the last one's place.
    for (entity, _) in &flashes {
        commands.entity(entity).despawn();
    }
    let brightest = out.light_color.into_iter().fold(0.0f32, f32::max);
    if brightest <= 1e-4 {
        return;
    }
    let [r, g, b] = out.light_color.map(|channel| channel / brightest);
    let colour = Color::linear_rgb(r, g, b);
    let lumens = crate::lamps::lumens_of(
        brightest * shell.settings.get("noolith.LampIntensity"),
        out.light_range,
    );
    trace!(
        "Noolith: the flash: {lumens} lm, {} m, {:?}, {} s",
        out.light_range, out.light_color, out.light_time
    );
    if rendering.raster {
        commands.spawn((
            PointLight {
                color: colour,
                intensity: lumens,
                range: out.light_range,
                radius: 0.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at),
            Flash {
                left: out.light_time,
            },
            DespawnOnExit(AppState::Playing),
        ));
    } else {
        let size = (out.light_range * 0.02).clamp(0.05, 0.5);
        let area = 4.0 * 3f32.sqrt() * size * size;
        let glow = materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: (colour.to_linear() * (lumens / (std::f32::consts::PI * area)))
                .with_alpha(1.0),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        });
        let ball = unit_ball.as_ref().map_or_else(
            || meshes.add(crate::lamps::octahedron(1.0)),
            |b| b.0.clone(),
        );
        commands.spawn((
            bevy::solari::prelude::RaytracingMesh3d(ball),
            MeshMaterial3d(glow),
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
            Flash {
                left: out.light_time,
            },
            DespawnOnExit(AppState::Playing),
        ));
    }
}

/// The camera with what it sees by.
type ViewQuery<'w, 's> = Query<
    'w,
    's,
    (&'static Transform, &'static Projection),
    (With<Camera3d>, With<LevelPart>, Without<InView>),
>;

/// Puts the hands (or a model with the hands in it) in front of the view,
/// once the camera is at the player's eyes. X-Ray draws them with a field of
/// view of their own, narrower than the level's: the same picture comes of
/// drawing them wider and taller across the view by as much
/// (`noolith_game::player::hud_scale`).
///
/// X-Ray also draws them in a depth range of their own, so that they are
/// always in front of the level, however near a wall is. The same comes of
/// drawing them smaller and nearer, by [`HANDS_NEAR`]: the picture is the
/// same, and the whole of them is nearer the eye than the player's capsule
/// lets a wall come.
fn follow_view(cameras: ViewQuery, mut in_view: Query<&mut Transform, With<InView>>) {
    let Some((camera, projection)) = cameras.iter().next() else {
        return;
    };
    let scale = match projection {
        Projection::Perspective(perspective) => rules::hud_scale(perspective.fov),
        _ => 1.0,
    };
    for mut place in &mut in_view {
        *place = Transform {
            translation: camera.translation,
            rotation: camera.rotation,
            scale: Vec3::new(scale, scale, 1.0) * HANDS_NEAR,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_is_in_front_of_the_view() {
        // 20 cm to the right, 10 down and 40 ahead, not turned: Bevy's view
        // looks along -z.
        let offset = space::xray_hud_offset([0.2, -0.1, 0.4], [0.0; 3]);
        assert!((offset.translation - Vec3::new(0.2, -0.1, -0.4)).length() < 1e-5);
        assert!(offset.rotation.angle_between(Quat::IDENTITY) < 1e-4);
        // A heading of 90 degrees turns what was ahead to the left, and a
        // pitch of 90 degrees up (`Fmatrix::setHPB`'s forward axis).
        let turned = space::xray_hud_offset([0.0; 3], [90.0, 0.0, 0.0]);
        let ahead = turned.rotation * Vec3::NEG_Z;
        assert!((ahead - Vec3::NEG_X).length() < 1e-4, "{ahead}");
        let pitched = space::xray_hud_offset([0.0; 3], [0.0, 90.0, 0.0]);
        let ahead = pitched.rotation * Vec3::NEG_Z;
        assert!((ahead - Vec3::Y).length() < 1e-4, "{ahead}");
    }

    #[test]
    fn a_model_with_the_hands_in_it_sits_in_the_view_itself() {
        let measures = HudMeasures {
            hands_position: [0.1, 0.0, 0.0],
            hands_orientation: [0.0; 3],
            item_position: [0.0, 0.2, 0.0],
            item_orientation: [0.0; 3],
            ..HudMeasures::default()
        };
        let (in_view, on_anchor) = placing(&measures, false);
        assert!((in_view.translation - Vec3::new(0.1, 0.0, 0.0)).length() < 1e-5);
        assert!((on_anchor.translation - Vec3::new(0.0, 0.2, 0.0)).length() < 1e-5);
        let (in_view, on_anchor) = placing(&measures, true);
        assert!((in_view.translation - Vec3::new(0.0, 0.2, 0.0)).length() < 1e-5);
        assert_eq!(on_anchor, Transform::IDENTITY);
    }

    #[test]
    fn a_sway_is_along_the_views_axes() {
        // Looking along X-Ray's z: its x is the view's right, z ahead.
        let local = space::xray_view_offset([0.0, 0.0, 1.0], [0.1, 0.2, 0.3]);
        assert!((local - Vec3::new(0.1, 0.2, -0.3)).length() < 1e-6);
        // Looking along X-Ray's x: its -z is the view's right.
        let local = space::xray_view_offset([1.0, 0.0, 0.0], [0.0, 0.0, -0.1]);
        assert!(
            (local - Vec3::new(0.1, 0.0, 0.0)).length() < 1e-6,
            "{local}"
        );
    }

    #[test]
    fn the_random_sequence_moves_on() {
        let mut seed = 0;
        let first = random(&mut seed);
        let second = random(&mut seed);
        assert!(first != 0 && second != 0 && first != second);
    }
}
