//! The player's game played without a window: a game of one rifle, as the
//! core's own tests have it, in a folder of its own.

use super::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use std::path::PathBuf;
use std::time::Duration;

const SYSTEM: &str = concat!(
    "[inventory]\nmax_belt = 5\n[actor]\n[actor_condition]\n",
    "[actor_hud]\nvisual = hands\nancor_0 = lead_gun\n",
    "[bullet_manager]\ngravity_const = 9.81\nair_resistance_k = 1\nmin_bullet_speed = 3\n",
    "collision_energy_min = 0.8\ncollision_energy_max = 0.6\nhit_probability_max_dist = 3\n",
    "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\nk_dist = 1\nk_disp = 1\n",
    "k_hit = 1\nk_impulse = 1\nk_ap = 0.45\nimpair = 1\nbuck_shot = 1\n",
    "[wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = wpn_ak_hud\n",
    "hit_power = 0.31, 0.32, 0.33, 0.34\nhit_impulse = 100\nfire_distance = 200\n",
    "bullet_speed = 550\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\n",
    "fire_modes = 1, -1\nammo_class = ammo_545\nfire_dispersion_base = 0.33\n",
    "cam_return = 0\ncam_relax_speed = 10\ncam_dispersion = 1.0\ncam_dispersion_inc = 0.5\n",
    "cam_dispersion_frac = 1.0\ncam_max_angle = 50\ncam_max_angle_horz = 5\n",
    "cam_step_angle_horz = 0.35\nzoom_cam_dispersion = 0.9\nPDM_disp_base = 0.5\n",
    "snd_shoot = weapons\\ak74_shot\nzoom_enabled = true\nscope_zoom_factor = 40\n",
    "[wpn_ak_hud]\nitem_visual = ak_hud\nanm_show = ak_draw\nanm_idle = ak_idle\n",
    "anm_reload = ak_reload\nanm_shots = ak_shoot\n",
);
const CONTROLS: &str = "bind wpn_fire mouse1\nbind wpn_zoom mouse2\nbind wpn_3 k3\n";

/// A game's folder with those configs, and an app playing a level of it with
/// the player standing in it, a rifle and its rounds among its things.
fn playing(name: &str) -> (App, PathBuf) {
    let folder =
        std::env::temp_dir().join(format!("noolith-bevy-game-{}-{name}", std::process::id()));
    let configs = folder.join("configs");
    std::fs::create_dir_all(&configs).expect("a folder for the test's game");
    std::fs::write(configs.join("system.ltx"), SYSTEM).expect("system.ltx");
    std::fs::write(configs.join("default_controls.ltx"), CONTROLS).expect("the controls");

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<GameMenu>()
        .init_resource::<crate::scripts::PlayerInput>()
        .add_message::<PlaySound>()
        .insert_resource(LevelChoice {
            game: "test_game".to_owned(),
            game_dir: folder.clone(),
            level: "test".to_owned(),
        })
        .insert_state(AppState::Playing)
        .add_plugins(GamePlugin)
        .add_systems(Update, no_hands.after(GameFrame));
    let mut rules = rules::Player::facing(0.0, 0.0);
    rules.place(true);
    app.world_mut()
        .spawn((Player::new(rules), Transform::from_xyz(0.0, 0.9, 0.0)));
    app.update();
    {
        let game = app.world().non_send::<Game>();
        let actor = game.player.actor_for(None);
        let mut actor = actor.borrow_mut();
        actor.inventory.add("wpn_ak", true).expect("a rifle");
        actor.inventory.add_ammo("ammo_545", 60);
    }
    (app, folder)
}

/// The hands aren't drawn here: each of their motions is over as it starts,
/// as when their models can't be read (hands.rs).
fn no_hands(game: Option<NonSend<Game>>, mut played: Local<i32>) {
    let Some(game) = game else { return };
    let mut hud = game.player.hud().borrow_mut();
    if hud.motion_serial() != *played {
        *played = hud.motion_serial();
        hud.set_motion_length(0.0);
    }
}

/// Runs frames, with the keys pressed in the first of them only. Returns the
/// shots fired and the sounds asked for.
fn frames(app: &mut App, count: usize) -> (usize, Vec<String>) {
    let (mut shots, mut sounds) = (0, Vec::new());
    for _ in 0..count {
        app.update();
        let world = app.world_mut();
        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        world.resource_mut::<ButtonInput<MouseButton>>().clear();
        shots += world.resource::<WeaponFrame>().0.shots.len();
        sounds.extend(
            world
                .resource_mut::<Messages<PlaySound>>()
                .drain()
                .map(|play| play.sound),
        );
    }
    (shots, sounds)
}

fn press(app: &mut App, button: MouseButton) {
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(button);
}

fn release(app: &mut App, button: MouseButton) {
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(button);
    frames(app, 1);
}

fn ammo(app: &App) -> i32 {
    let actor = app.world().non_send::<Game>().player.actor_for(None);
    let item = actor.borrow().active_item().expect("a weapon in hand");
    item.borrow().ammo
}

/// The view's pitch, and the zoom's field of view.
fn view(app: &mut App) -> (f32, f32) {
    let mut players = app.world_mut().query::<&Player>();
    let player = players.single(app.world()).expect("the player");
    (player.rules.pitch, player.rules.zoom_fov)
}

#[test]
fn the_keys_work_the_weapon() {
    let (mut app, folder) = playing("keys");
    // Nothing in hand: the trigger does nothing.
    press(&mut app, MouseButton::Left);
    assert_eq!(frames(&mut app, 10).0, 0);
    release(&mut app, MouseButton::Left);

    // 3 takes the rifle out.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Digit3);
    frames(&mut app, 10);
    assert_eq!(ammo(&app), 30);

    // The trigger held: 600 rounds a minute for half a second, each with its
    // sound, and the recoil lifting the view.
    press(&mut app, MouseButton::Left);
    let (shots, sounds) = frames(&mut app, 30);
    assert!((4..=6).contains(&shots), "{shots} shots");
    assert_eq!(ammo(&app), 30 - shots as i32);
    assert_eq!(sounds.len(), shots);
    assert!(sounds.iter().all(|sound| sound == "weapons\\ak74_shot"));
    assert!(view(&mut app).0 > 0.001, "the recoil lifts the view");

    // Let go: no more.
    release(&mut app, MouseButton::Left);
    assert_eq!(frames(&mut app, 20).0, 0);

    // The zoom narrows the view while its key is held: the scope's factor of
    // 40 is 30 degrees up and down, 50.9 across a screen of 16 to 9.
    press(&mut app, MouseButton::Right);
    frames(&mut app, 2);
    let zoom = view(&mut app).1;
    assert!((zoom - 50.94).abs() < 0.1, "{zoom}");
    release(&mut app, MouseButton::Right);
    frames(&mut app, 1);
    assert_eq!(view(&mut app).1, 0.0);

    // Noolith's menu takes the keys, and the trigger with them.
    press(&mut app, MouseButton::Left);
    assert!(frames(&mut app, 12).0 > 0);
    app.world_mut().resource_mut::<GameMenu>().open = true;
    frames(&mut app, 1);
    assert_eq!(frames(&mut app, 20).0, 0);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_magazine_fired_out_is_reloaded() {
    let (mut app, folder) = playing("reload");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Digit3);
    frames(&mut app, 10);
    // The trigger held for four seconds: the 30 rounds go in three, then the
    // rifle is reloaded from the boxes and fires on.
    press(&mut app, MouseButton::Left);
    let (shots, _) = frames(&mut app, 240);
    assert!(shots > 30, "{shots} shots");
    let actor = app.world().non_send::<Game>().player.actor_for(None);
    assert!(
        actor.borrow().inventory.ammo_count("ammo_545") < 60,
        "a magazine's rounds came out of the boxes"
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_actor_is_kept_between_the_games_levels() {
    let (mut app, folder) = playing("levels");
    let before = Rc::as_ptr(&app.world().non_send::<Game>().player);
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Loading);
    frames(&mut app, 2);
    app.world_mut().resource_mut::<LevelChoice>().level = "other".to_owned();
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    frames(&mut app, 2);
    let game = app.world().non_send::<Game>();
    assert_eq!(Rc::as_ptr(&game.player), before);
    assert!(
        game.player
            .actor_for(None)
            .borrow()
            .inventory
            .find_section("wpn_ak")
            .is_some(),
        "the rifle came along"
    );
    let _ = std::fs::remove_dir_all(folder);
}
