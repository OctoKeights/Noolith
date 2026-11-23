//! Headless tests for Stage 7 (`game_ui`): scripted `MAIN_MNU` opening and
//! quad generation, keyboard DIK input and `"start server(...)"` new-game
//! transitions, `.scop` saved-game round-tripping, physics pause syncing, and
//! the post-death menu timer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use avian3d::prelude::{Physics, PhysicsTime};
use bevy::asset::AssetPlugin;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;

use noolith_data::ui::core::DrawQuad;
use noolith_game::game_ui::UiCommand;
use noolith_game::player as rules;

use super::render::GameUiDrawList;
use super::{GamePaused, GameUiPlugin, GameUiState, LoadedSave, OpenGameMainMenu, QueueUiCommand};
use crate::AppState;
use crate::game::{Game, GamePlugin};
use crate::game_menu::GameMenuPlugin;
use crate::loading::LevelChoice;
use crate::menu::MenuRoot;
use crate::player::Player;
use crate::scripts::{Scripts, ScriptsPlugin};
use crate::shell::Shell;
use crate::sound::{ActiveSoundGame, PlaySound};

const SYSTEM_LTX: &str = concat!(
    "[inventory]\nmax_belt = 5\nmax_weight = 50\n",
    "[actor]\nmax_item_mass = 50\n",
    "[actor_condition]\n",
    "[actor_hud]\nvisual = hands\nancor_0 = lead_gun\n",
    "[bullet_manager]\n",
    "[medkit]\nclass = II_MEDKI\ninv_name = Medkit\ninv_weight = 0.2\ncost = 200\n",
    "inv_grid_width = 1\ninv_grid_height = 1\ninv_grid_x = 0\ninv_grid_y = 0\n",
    "eat_health = 0.5\n",
);

const ALIFE_LTX: &str =
    "[alife]\ntime_factor = 10\nstart_time = 09:00:00\nstart_date = 01.06.2012\n";
const CONTROLS_LTX: &str = "bind quick_save kF5\nbind quick_load kF9\nbind use kF\n";
const SCRIPT_LTX: &str = "[common]\nscript = \nclass_registrators = ui_main_menu.register\n";

const G_SCRIPT: &str = "function start_game_callback() end\n";

const MAIN_MENU_SCRIPT: &str = r#"
function register(factory)
    factory:register("ui_main_menu.main_menu", "MAIN_MNU", "MAIN_MNU")
end

class "main_menu" (CUIScriptWnd)

function main_menu:__init() super()
    self:SetWndRect(Frect():set(0, 0, 1024, 768))
    self.bg = CUIStatic()
    self.bg:SetWndRect(Frect():set(10, 20, 210, 120))
    self.bg:InitTexture("$white")
    self:AttachChild(self.bg)
end

function main_menu:OnKeyboard(dik, keyboard_action)
    CUIScriptWnd.OnKeyboard(self, dik, keyboard_action)
    if keyboard_action == ui_events.WINDOW_KEY_PRESSED then
        if dik == DIK_keys.DIK_RETURN then
            get_console():execute("start server(all/single/alife/new) client(localhost)")
            return true
        elseif dik == DIK_keys.DIK_Q then
            get_console():execute("quit")
            return true
        end
    end
    return true
end
"#;

fn temp_game_dir(tag: &str) -> (PathBuf, PathBuf) {
    let root =
        std::env::temp_dir().join(format!("noolith-bevy-game-ui-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data_root = root.join("ConvertedData");
    let game_dir = data_root.join("cop_test");
    std::fs::create_dir_all(game_dir.join("configs")).unwrap();
    std::fs::create_dir_all(game_dir.join("scripts")).unwrap();
    std::fs::create_dir_all(game_dir.join("levels/zaton")).unwrap();
    std::fs::write(game_dir.join("configs/system.ltx"), SYSTEM_LTX).unwrap();
    std::fs::write(game_dir.join("configs/alife.ltx"), ALIFE_LTX).unwrap();
    std::fs::write(game_dir.join("configs/default_controls.ltx"), CONTROLS_LTX).unwrap();
    std::fs::write(game_dir.join("configs/script.ltx"), SCRIPT_LTX).unwrap();
    std::fs::write(game_dir.join("scripts/_g.script"), G_SCRIPT).unwrap();
    std::fs::write(
        game_dir.join("scripts/ui_main_menu.script"),
        MAIN_MENU_SCRIPT,
    )
    .unwrap();
    (root, game_dir)
}

fn headless_ui_app(root: &Path, initial_state: AppState) -> App {
    let settings_path = root.join("Settings.ini");
    let data_root = root.join("ConvertedData");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
        .init_asset::<Image>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.1,
        )))
        .init_resource::<Time<Physics>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ActiveSoundGame>()
        .add_message::<CursorMoved>()
        .add_message::<bevy::input::mouse::MouseWheel>()
        .add_message::<KeyboardInput>()
        .add_message::<PlaySound>()
        .insert_resource(Shell::new(Some(settings_path), data_root))
        .insert_state(initial_state)
        .add_plugins((GameMenuPlugin, GamePlugin, ScriptsPlugin, GameUiPlugin));
    // Primary window so input coordinate scaling (`1024x768`) has dimensions.
    app.world_mut().spawn((
        Window {
            resolution: (1280, 720).into(),
            ..default()
        },
        PrimaryWindow,
    ));
    app
}

#[test]
fn scripted_main_menu_opens_draws_quads_and_starts_new_game() {
    let (root, game_dir) = temp_game_dir("menu");
    let mut app = headless_ui_app(&root, AppState::Menu);
    let menu_root = app.world_mut().spawn((MenuRoot, Node::default())).id();
    app.add_systems(
        Update,
        (|game_ui: Res<GameUiState>, mut roots: Query<&mut Node, With<MenuRoot>>| {
            for mut node in &mut roots {
                node.display = if game_ui.menu_active {
                    Display::None
                } else {
                    Display::Flex
                };
            }
        })
        .run_if(in_state(AppState::Menu)),
    );

    app.world_mut().write_message(OpenGameMainMenu {
        game: "cop_test".to_owned(),
        game_dir: game_dir.clone(),
    });
    app.update();
    app.update();

    let state = *app.world().resource::<GameUiState>();
    assert!(state.menu_active && state.captures_input);
    assert_eq!(
        app.world().entity(menu_root).get::<Node>().unwrap().display,
        Display::None
    );

    let draw_list = app.world().resource::<GameUiDrawList>();
    assert!(
        draw_list.vertices.len() >= 4 && !draw_list.batches.is_empty(),
        "expected scripted MAIN_MNU $white static to emit DrawQuad vertices"
    );

    // Press Enter (`DIK_RETURN`) inside the scripted menu to start a new game.
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::Enter,
        logical_key: Key::Enter,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window,
    });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Loading
    );
    let choice = app.world().resource::<LevelChoice>();
    assert_eq!(choice.game, "cop_test");
    assert_eq!(choice.level, "zaton");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn saved_games_round_trip_pose_inventory_world_and_clock() {
    let (root, game_dir) = temp_game_dir("saves");
    let mut app = headless_ui_app(&root, AppState::Playing);
    app.insert_resource(LevelChoice {
        game: "cop_test".to_owned(),
        game_dir: game_dir.clone(),
        level: "zaton".to_owned(),
    });

    let yaw = 45.0_f32.to_radians();
    let pitch = -15.0_f32.to_radians();
    let mut player_rules = rules::Player::facing(yaw, pitch);
    player_rules.place(true);
    let feet = Vec3::new(12.0, 3.5, -40.0);
    let capsule_centre = feet + Vec3::Y * player_rules.half_height();
    let player_entity = app
        .world_mut()
        .spawn((
            Player::new(player_rules),
            Transform::from_translation(capsule_centre),
        ))
        .id();

    // First frame opens `Game` and initializes the level's world.
    app.update();
    {
        let game = app.world().non_send::<Game>();
        let actor = game.player.actor_for(None);
        actor.borrow_mut().money = 4200;
        actor.borrow_mut().inventory.add("medkit", true).unwrap();
        game.player
            .world()
            .borrow_mut()
            .add_new("medkit", &[5.0, 1.0, 8.0]);
    }

    // Save the game (also exercising autosave-style names with ':' and '...').
    app.world_mut()
        .write_message(QueueUiCommand(UiCommand::SaveGame(
            "player - Zaton: Stingray 2...".to_owned(),
        )));
    app.world_mut()
        .write_message(QueueUiCommand(UiCommand::SaveGame("zaton_1".to_owned())));
    app.update();

    let autosave_file = root.join("Saves/cop_test/player - Zaton_ Stingray 2.scop");
    assert!(
        autosave_file.is_file(),
        "expected sanitized autosave {} to exist",
        autosave_file.display()
    );
    let save_file = root.join("Saves/cop_test/zaton_1.scop");
    assert!(
        save_file.is_file(),
        "expected {} to exist",
        save_file.display()
    );

    // Mutate actor and player pose so we verify `LoadLastSave` truly restores them.
    {
        let game = app.world().non_send::<Game>();
        game.player.new_game_actor(None);
        assert_eq!(game.player.actor_for(None).borrow().money, 0);
        assert!(game.player.world().borrow().items().is_empty());
    }
    app.world_mut()
        .entity_mut(player_entity)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::ZERO;

    app.world_mut()
        .write_message(QueueUiCommand(UiCommand::LoadLastSave));
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Loading
    );
    let loaded = app.world().resource::<LoadedSave>();
    assert!(
        (loaded.feet - feet).length() < 1e-3,
        "feet {:?} != {:?}",
        loaded.feet,
        feet
    );
    assert!((loaded.yaw - yaw).abs() < 1e-4);
    assert!((loaded.pitch - pitch).abs() < 1e-4);

    let game = app.world().non_send::<Game>();
    let actor = game.player.actor_for(None);
    assert_eq!(actor.borrow().money, 4200);
    assert!(actor.borrow().inventory.find_section("medkit").is_some());
    assert_eq!(game.player.world().borrow().items().len(), 1);

    // Unused import check guard on DrawQuad in case future refactors trim imports.
    let _ = DrawQuad::default();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn pause_menu_freezes_physics_and_death_opens_menu_after_delay() {
    let (root, game_dir) = temp_game_dir("pause_death");
    let mut app = headless_ui_app(&root, AppState::Playing);
    app.insert_resource(LevelChoice {
        game: "cop_test".to_owned(),
        game_dir,
        level: "zaton".to_owned(),
    });

    let mut player_rules = rules::Player::facing(0.0, 0.0);
    player_rules.place(true);
    app.world_mut().spawn((
        Player::new(player_rules),
        Transform::from_xyz(0.0, 1.0, 0.0),
    ));

    // Bring scripts and actor online (prepare_scripts runs in Loading, or
    // bring_actor starts them immediately in Playing).
    app.update();
    app.update();

    assert!(!app.world().resource::<GamePaused>().0);
    assert!(!app.world().resource::<Time<Physics>>().is_paused());

    // Open the game's pause menu over the level.
    app.world()
        .non_send::<Scripts>()
        .engine
        .execute_console("main_menu on");
    app.update();

    assert!(app.world().resource::<GamePaused>().0);
    assert!(app.world().resource::<Time<Physics>>().is_paused());
    assert!(app.world().resource::<GameUiState>().menu_active);

    // Close the pause menu: physics and game unpause.
    app.world()
        .non_send::<Scripts>()
        .engine
        .execute_console("main_menu off");
    app.update();

    assert!(!app.world().resource::<GamePaused>().0);
    assert!(!app.world().resource::<Time<Physics>>().is_paused());

    // Kill the actor: after > 4.0 s (each manual frame is 0.1 s -> 42 frames),
    // the death timer opens the main menu automatically.
    {
        let game = app.world().non_send::<Game>();
        let actor = game.player.actor_for(None);
        actor.borrow_mut().condition.health = -1.0;
        assert!(game.player.actor_status().dead);
    }
    for _ in 0..35 {
        app.update();
    }
    assert!(
        !app.world().resource::<GameUiState>().menu_active,
        "death menu should wait 4 seconds before opening"
    );
    for _ in 0..10 {
        app.update();
    }
    assert!(
        app.world().resource::<GameUiState>().menu_active,
        "death menu should open automatically after 4 seconds"
    );

    let _ = std::fs::remove_dir_all(&root);
}
