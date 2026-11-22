//! Interactive developer console and on-screen debug texture viewer: the Bevy
//! port of Unreal's runtime `noolith.*` console commands across `Source/Noolith/`,
//! `NoolithTestBootstrap.cpp` (`noolith.Later`, `noolith.Shot`), and
//! `ANoolithDebugHUD` (`NoolithDebugHUD.cpp`, on the `unreal-last` branch).
//!
//! Press `` ` `` (`Backquote`) to open or close the console overlay (`Escape`
//! also closes it). `ArrowUp` and `ArrowDown` recall command history, `Tab`
//! completes `noolith.*` commands and settings, and `Enter` runs the command.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemState;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::solari::prelude::RaytracingMesh3d;
use bevy::text::{EditableText, EditableTextFilter, TextEdit};
use bevy::window::PrimaryWindow;

use noolith_data::texture_enhance::decode_ntex;
use noolith_data::ui::input::key_code_from_name;
use noolith_data::weather::parse_game_time;
use noolith_game::animation::{Animator, model_key};
use noolith_game::console::{
    COMMANDS, audit_textures, complete_prefix, longest_common_prefix, parse_end_play, parse_goto,
    parse_later, parse_shot, parse_test_args, split_command,
};
use noolith_game::game_ui::parse_console_command;
use noolith_game::games::{list_game_levels, list_levels, unconverted};
use noolith_game::installs::{self, ConvertRequest};
use noolith_game::materials::texture_key;
use noolith_game::settings::{all_settings, setting};

use crate::environment::LevelEnvironment;
use crate::game_menu::GameMenu;
use crate::game_ui::render::UiTextures;
use crate::game_ui::{LoadedSave, OpenGameMainMenu, QueueUiCommand};
use crate::level::{self, LevelPart, Rendering};
use crate::loading::LevelChoice;
use crate::materials::{self, MaterialAssets, Raster};
use crate::menu::FolderBox;
use crate::models::{self, AnimatedModel, ModelAssets, Placing, RuntimeModels, SpawnedCharacter};
use crate::particles::{ParticleAssets, ParticleCache, PlayParticles};
use crate::people::People;
use crate::player::Player;
use crate::scripts::{self, Scripts};
use crate::shell::Shell;
use crate::sound::{self, PlaySound};
use crate::test_run::{request_shot, start_test_sequence};
use crate::{AppState, game, menu, scene, space, ui};

const MAX_LOG_LINES: usize = 200;
const MAX_HISTORY: usize = 100;

/// Colour tone of a console output line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleTone {
    Echo,
    Info,
    Warn,
}

impl ConsoleTone {
    fn colour(self) -> Color {
        match self {
            ConsoleTone::Echo => ui::ACCENT,
            ConsoleTone::Info => ui::TEXT,
            ConsoleTone::Warn => Color::srgb(1.0, 0.65, 0.2),
        }
    }
}

/// Active `noolith.ScriptProfileNow` sampling session.
#[derive(Clone, Copy, Debug)]
struct ActiveScriptProfile {
    remaining: f32,
    duration: f64,
    frames: u64,
}

/// Developer console state (`Resource`).
#[derive(Resource, Default)]
pub struct ConsoleState {
    pub open: bool,
    lines: VecDeque<(String, ConsoleTone)>,
    revision: u64,
    history: Vec<String>,
    history_cursor: Option<usize>,
    draft: String,
    pending: VecDeque<String>,
    /// Startup `--cmd` commands that wait until the requested level enters `Playing`.
    pending_on_play: VecDeque<String>,
    later: Vec<(f32, String)>,
    end_play: Option<(f32, bool)>,
    active_profile: Option<ActiveScriptProfile>,
}

impl ConsoleState {
    pub fn log(&mut self, tone: ConsoleTone, message: impl Into<String>) {
        let text = message.into();
        for line in text.lines() {
            if self.lines.len() >= MAX_LOG_LINES {
                self.lines.pop_front();
            }
            self.lines.push_back((line.to_owned(), tone));
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear_lines(&mut self) {
        self.lines.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    #[cfg(test)]
    pub fn lines(&self) -> &VecDeque<(String, ConsoleTone)> {
        &self.lines
    }

    pub fn queue(&mut self, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.pending.push_back(cmd);
        }
    }

    pub fn queue_on_play(&mut self, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.pending_on_play.push_back(cmd);
        }
    }

    pub fn queue_later(&mut self, seconds: f32, command: impl Into<String>) {
        let cmd = command.into();
        if !cmd.trim().is_empty() {
            self.later.push((seconds.max(0.0), cmd));
        }
    }
}

/// Enqueues a console command on `world` for execution this frame.
pub fn enqueue_command(world: &mut World, command: impl Into<String>) {
    world.get_resource_or_init::<ConsoleState>().queue(command);
}

/// Schedules a console command on `world` after `seconds` (`noolith.Later`).
pub fn enqueue_later(world: &mut World, seconds: f32, command: impl Into<String>) {
    world
        .get_resource_or_init::<ConsoleState>()
        .queue_later(seconds, command);
}

/// On-screen texture preview (`ANoolithDebugHUD` / `noolith.ShowTexture`).
#[derive(Resource, Default)]
pub struct ShownTexture {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub image: Option<Handle<Image>>,
    revision: u64,
}

#[derive(Component)]
struct ConsoleRoot;

#[derive(Component)]
struct ConsoleLogArea;

#[derive(Component)]
struct ConsoleInput;

#[derive(Component)]
struct ShownTextureRoot;

pub struct ConsolePlugin;

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConsoleState>()
            .init_resource::<ShownTexture>()
            .add_systems(
                Update,
                (
                    handle_console_keys,
                    tick_console_timers,
                    run_console_commands,
                    sync_console_ui,
                    sync_shown_texture_ui,
                )
                    .chain(),
            );
    }
}

fn replace_input_text(editable: &mut EditableText, text: &str) {
    editable.clear();
    if !text.is_empty() {
        editable.queue_edit(TextEdit::Insert(text.into()));
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_console_keys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut focus: Option<ResMut<InputFocus>>,
    folder_boxes: Query<(), With<FolderBox>>,
    mut inputs: Query<(Entity, &mut EditableText), With<ConsoleInput>>,
    mut console: ResMut<ConsoleState>,
) {
    let Some(keys) = keys else {
        return;
    };

    if keys.just_pressed(KeyCode::Backquote) {
        let in_other_box = focus
            .as_ref()
            .and_then(|f| f.get())
            .is_some_and(|entity| folder_boxes.contains(entity));
        if !in_other_box {
            console.open = !console.open;
            if !console.open
                && let Some(ref mut f) = focus
            {
                f.clear();
            }
            return;
        }
    }

    if !console.open {
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        console.open = false;
        if let Some(ref mut f) = focus {
            f.clear();
        }
        return;
    }

    let Ok((input_entity, mut editable)) = inputs.single_mut() else {
        return;
    };
    if let Some(ref mut f) = focus
        && f.get() != Some(input_entity)
    {
        f.set(input_entity, FocusCause::Navigated);
    }

    if keys.just_pressed(KeyCode::Enter) && !editable.is_composing() {
        let line = editable.value().to_string();
        let trimmed = line.trim().to_owned();
        editable.clear();
        console.history_cursor = None;
        console.draft.clear();
        if !trimmed.is_empty() {
            console.log(ConsoleTone::Echo, format!("> {trimmed}"));
            if console.history.last() != Some(&trimmed) {
                if console.history.len() >= MAX_HISTORY {
                    console.history.remove(0);
                }
                console.history.push(trimmed.clone());
            }
            console.queue(trimmed);
        }
        return;
    }

    if keys.just_pressed(KeyCode::ArrowUp) && !console.history.is_empty() {
        let next = match console.history_cursor {
            None => {
                console.draft = editable.value().to_string();
                console.history.len() - 1
            }
            Some(idx) => idx.saturating_sub(1),
        };
        console.history_cursor = Some(next);
        let recalled = console.history[next].clone();
        replace_input_text(&mut editable, &recalled);
        return;
    }

    if keys.just_pressed(KeyCode::ArrowDown)
        && let Some(idx) = console.history_cursor
    {
        if idx + 1 < console.history.len() {
            let next = idx + 1;
            console.history_cursor = Some(next);
            let recalled = console.history[next].clone();
            replace_input_text(&mut editable, &recalled);
        } else {
            console.history_cursor = None;
            let draft = console.draft.clone();
            replace_input_text(&mut editable, &draft);
        }
        return;
    }

    if keys.just_pressed(KeyCode::Tab) {
        let current = editable.value().to_string();
        let trimmed = current.trim_start();
        if !trimmed.contains(char::is_whitespace) && !trimmed.is_empty() {
            let matches = complete_prefix(trimmed);
            if matches.len() == 1 {
                let completed = format!("{} ", matches[0]);
                replace_input_text(&mut editable, &completed);
            } else if matches.len() > 1 {
                let shared = longest_common_prefix(&matches);
                if shared.len() > trimmed.len() {
                    replace_input_text(&mut editable, shared);
                }
                console.log(ConsoleTone::Info, format!("  {}", matches.join("  ")));
            }
        }
    }
}

fn tick_console_timers(world: &mut World) {
    let dt = world.get_resource::<Time>().map_or(0.0, Time::delta_secs);
    let in_playing = world
        .get_resource::<State<AppState>>()
        .is_some_and(|s| *s.get() == AppState::Playing);

    let (due_commands, end_play_now, profile_done) = {
        let mut console = world.resource_mut::<ConsoleState>();
        let mut due = Vec::new();
        if in_playing {
            while let Some(cmd) = console.pending_on_play.pop_front() {
                due.push(cmd);
            }
        }
        let mut i = 0;
        while i < console.later.len() {
            console.later[i].0 -= dt;
            if console.later[i].0 <= 0.0 {
                let (_, cmd) = console.later.remove(i);
                due.push(cmd);
            } else {
                i += 1;
            }
        }
        let mut end_now = None;
        if let Some((ref mut remaining, quit)) = console.end_play {
            *remaining -= dt;
            if *remaining <= 0.0 {
                end_now = Some(quit);
                console.end_play = None;
            }
        }
        let mut prof_done = None;
        if let Some(ref mut prof) = console.active_profile {
            prof.remaining -= dt;
            prof.frames += 1;
            if prof.remaining <= 0.0 {
                prof_done = Some((prof.duration, prof.frames));
                console.active_profile = None;
            }
        }
        (due, end_now, prof_done)
    };

    for cmd in due_commands {
        world.resource_mut::<ConsoleState>().queue(cmd);
    }

    if let Some((duration, frames)) = profile_done {
        let lines = world
            .get_non_send::<Scripts>()
            .filter(|s| s.engine.is_profiling())
            .map(|s| scripts::report_script_profile(&s.engine, "play", duration, frames))
            .unwrap_or_default();
        let mut console = world.resource_mut::<ConsoleState>();
        for line in lines {
            info!("{line}");
            console.log(ConsoleTone::Info, line);
        }
    }

    if let Some(quit) = end_play_now {
        if quit {
            world.write_message(AppExit::Success);
        } else if world.contains_resource::<NextState<AppState>>() {
            world
                .resource_mut::<NextState<AppState>>()
                .set(AppState::Menu);
        }
    }
}

fn sync_console_ui(
    mut commands: Commands,
    console: Res<ConsoleState>,
    mut focus: Option<ResMut<InputFocus>>,
    roots: Query<Entity, With<ConsoleRoot>>,
    areas: Query<Entity, With<ConsoleLogArea>>,
    mut shown_revision: Local<Option<u64>>,
) {
    if !console.open {
        for root in &roots {
            commands.entity(root).despawn();
        }
        *shown_revision = None;
        return;
    }

    if roots.is_empty() {
        let mut log_entity = None;
        let mut input_entity = None;
        commands
            .spawn((
                ConsoleRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: px(0),
                    top: px(0),
                    height: percent(46),
                    padding: UiRect::axes(px(16), px(12)),
                    border: UiRect::bottom(px(2)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.025, 0.02, 0.92)),
                BorderColor::all(ui::ACCENT),
                GlobalZIndex(2000),
            ))
            .with_children(|root| {
                root.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|header| {
                    header.spawn(ui::label("NOOLITH CONSOLE", 11.0, ui::ACCENT));
                    header.spawn(ui::label(
                        "Tab: complete  |  Up/Down: history  |  ` or Esc: close  |  help: commands",
                        9.0,
                        ui::DIM,
                    ));
                });
                log_entity = Some(root.spawn((ConsoleLogArea, ui::scroll_column())).id());
                root.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(8),
                    ..default()
                })
                .with_children(|prompt| {
                    prompt.spawn(ui::label(">", 12.0, ui::ACCENT));
                    input_entity = Some(
                        prompt
                            .spawn((
                                ConsoleInput,
                                ui::text_input(11.0),
                                EditableTextFilter::new(|ch| ch != '`' && ch != '~'),
                            ))
                            .id(),
                    );
                });
            });
        if let (Some(f), Some(input)) = (focus.as_mut(), input_entity) {
            f.set(input, FocusCause::Navigated);
        }
        if let Some(area) = log_entity {
            rebuild_log_lines(&mut commands, area, &console);
            *shown_revision = Some(console.revision);
        }
        return;
    }

    if *shown_revision != Some(console.revision)
        && let Ok(area) = areas.single()
    {
        commands.entity(area).despawn_children();
        rebuild_log_lines(&mut commands, area, &console);
        *shown_revision = Some(console.revision);
    }
}

fn rebuild_log_lines(commands: &mut Commands, area: Entity, console: &ConsoleState) {
    commands.entity(area).with_children(|parent| {
        if console.lines.is_empty() {
            parent.spawn(ui::label(
                "Type 'help' to list Noolith's commands and settings.",
                10.0,
                ui::DIM,
            ));
        } else {
            for (line, tone) in &console.lines {
                parent.spawn(ui::label(line.clone(), 10.0, tone.colour()));
            }
        }
    });
}

fn sync_shown_texture_ui(
    mut commands: Commands,
    shown: Res<ShownTexture>,
    windows: Query<&Window, With<PrimaryWindow>>,
    roots: Query<Entity, With<ShownTextureRoot>>,
    mut built_revision: Local<Option<u64>>,
) {
    if shown.image.is_none() {
        for root in &roots {
            commands.entity(root).despawn();
        }
        *built_revision = None;
        return;
    }
    if *built_revision == Some(shown.revision) && !roots.is_empty() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(ref handle) = shown.image else {
        return;
    };
    let (max_w, max_h) = windows.single().ok().map_or((512.0, 512.0), |win| {
        (
            (win.width() * 0.5).min(512.0),
            (win.height() * 0.5).min(512.0),
        )
    });
    let (w, h) = (shown.width.max(1) as f32, shown.height.max(1) as f32);
    let scale = (max_w / w).min(max_h / h).min(4.0);
    let (draw_w, draw_h) = ((w * scale).max(1.0), (h * scale).max(1.0));
    let caption = format!(
        "{} ({}x{}{})",
        shown.label,
        shown.width,
        shown.height,
        if shown.alpha { ", alpha" } else { "" }
    );

    commands
        .spawn((
            ShownTextureRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(24),
                top: px(48),
                padding: UiRect::all(px(8)),
                border: UiRect::all(px(1)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.02, 0.88)),
            BorderColor::all(ui::ACCENT),
            GlobalZIndex(1500),
        ))
        .with_children(|card| {
            card.spawn(ui::label(caption, 10.0, Color::WHITE));
            card.spawn((
                ImageNode::new(handle.clone()),
                Node {
                    width: px(draw_w),
                    height: px(draw_h),
                    ..default()
                },
            ));
        });
    *built_revision = Some(shown.revision);
}

fn emit(world: &mut World, tone: ConsoleTone, message: impl Into<String>) {
    let text = message.into();
    match tone {
        ConsoleTone::Warn => warn!("{text}"),
        ConsoleTone::Info | ConsoleTone::Echo => info!("{text}"),
    }
    if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
        console.log(tone, text);
    }
}

fn active_game_dir(world: &World) -> Option<(String, PathBuf)> {
    if let Some(choice) = world.get_resource::<LevelChoice>() {
        return Some((choice.game.clone(), choice.game_dir.clone()));
    }
    if let Some(scripts) = world.get_non_send::<Scripts>() {
        return Some((scripts.game().to_owned(), scripts.game_dir().to_path_buf()));
    }
    None
}

fn run_console_commands(world: &mut World) {
    loop {
        let next = world
            .get_resource_mut::<ConsoleState>()
            .and_then(|mut c| c.pending.pop_front());
        let Some(line) = next else {
            break;
        };
        execute_line(world, &line);
    }
}

fn execute_line(world: &mut World, line: &str) {
    let Some(parsed) = split_command(line) else {
        return;
    };
    let cmd_lower = parsed.command.to_ascii_lowercase();

    match cmd_lower.as_str() {
        "help" | "?" => cmd_help(world, parsed.args.first().map_or("", String::as_str)),
        "clear" | "cls" => {
            if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
                console.clear_lines();
            }
        }
        "quit" | "exit" => {
            world.write_message(AppExit::Success);
        }
        "noolith.dataroot" => cmd_data_root(world, &parsed.raw_args),
        "noolith.levels" => cmd_levels(world),
        "noolith.listlevels" => cmd_list_levels(world),
        "noolith.loadlevel" => cmd_load_level(world, &parsed.args),
        "noolith.mainmenu" => cmd_main_menu(world, &parsed.args),
        "noolith.detectgames" => cmd_detect_games(world),
        "noolith.convert" => cmd_convert(world, &parsed.args),
        "noolith.addgame" => cmd_add_game(world, &parsed.raw_args, &parsed.args),
        "noolith.removegame" => cmd_remove_game(world, &parsed.raw_args, &parsed.args),
        "noolith.fly" => cmd_fly(world, &parsed.args),
        "noolith.noclip" => cmd_noclip(world, &parsed.args),
        "noolith.goto" => cmd_goto(world, &parsed.args),
        "noolith.time" => cmd_time(world, &parsed.args),
        "noolith.weather" => cmd_weather(world, &parsed.args),
        "noolith.playsound" => cmd_play_sound(world, &parsed.args),
        "noolith.soundenv" => cmd_sound_env(world),
        "noolith.showtexture" => cmd_show_texture(world, &parsed.args),
        "noolith.testtextures" => cmd_test_textures(world, &parsed.args),
        "noolith.spawnmodel" => cmd_spawn_model(world, &parsed.args),
        "noolith.spawncharacter" => cmd_spawn_character(world, &parsed.args),
        "noolith.playmotion" => cmd_play_motion(world, &parsed.args),
        "noolith.playparticles" => cmd_play_particles(world, &parsed.args),
        "noolith.clearcache" => cmd_clear_cache(world),
        "noolith.lua" => cmd_lua(world, &parsed.raw_args),
        "noolith.checkscripts" => cmd_check_scripts(world, &parsed.args),
        "noolith.scriptreport" => cmd_script_report(world),
        "noolith.scriptprofilenow" => cmd_script_profile_now(world, &parsed.args),
        "noolith.alifereport" => cmd_alife_report(world),
        "noolith.resetscripts" => {
            scripts::restart_scripts(world);
            emit(world, ConsoleTone::Info, "Noolith: script engine reset");
        }
        "noolith.key" => cmd_key(world, &parsed.args),
        "noolith.uiquads" => cmd_ui_quads(world),
        "noolith.shot" => cmd_shot(world, &parsed.args),
        "noolith.later" => cmd_later(world, &parsed.raw_args),
        "noolith.endplay" => cmd_end_play(world, &parsed.args),
        "noolith.test" => cmd_test(world, &parsed.args),
        _ => {
            if let Some(def) = setting(&parsed.command) {
                cmd_setting(
                    world,
                    def.name,
                    def.label,
                    def.min,
                    def.max,
                    def.default,
                    def.toggle,
                    &parsed.args,
                );
            } else if let Some(ui_cmd) = parse_console_command(line) {
                world.write_message(QueueUiCommand(ui_cmd));
            } else {
                emit(
                    world,
                    ConsoleTone::Warn,
                    format!(
                        "Unknown command '{}' (type 'help' to list commands).",
                        parsed.command
                    ),
                );
            }
        }
    }
}

fn cmd_help(world: &mut World, filter: &str) {
    let needle = filter.trim().to_ascii_lowercase();
    let mut lines = Vec::new();
    for cmd in COMMANDS {
        if needle.is_empty()
            || cmd.name.to_ascii_lowercase().contains(&needle)
            || cmd.summary.to_ascii_lowercase().contains(&needle)
        {
            lines.push(format!("  {:<28} - {}", cmd.usage, cmd.summary));
        }
    }
    if let Some(shell) = world.get_resource::<Shell>() {
        for s in all_settings() {
            if needle.is_empty()
                || s.name.to_ascii_lowercase().contains(&needle)
                || s.label.to_ascii_lowercase().contains(&needle)
            {
                lines.push(format!(
                    "  {:<28} = {} ({})",
                    s.name,
                    shell.settings.get(s.name),
                    s.label
                ));
            }
        }
    }
    if lines.is_empty() {
        emit(
            world,
            ConsoleTone::Info,
            format!("No commands or settings matching '{filter}'."),
        );
    } else if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
        for line in lines {
            console.log(ConsoleTone::Info, line);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cmd_setting(
    world: &mut World,
    name: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    default: f32,
    toggle: bool,
    args: &[String],
) {
    let Some(mut shell) = world.get_resource_mut::<Shell>() else {
        return;
    };
    if let Some(first) = args.first() {
        let parsed = match first.to_ascii_lowercase().as_str() {
            "on" | "true" => Some(1.0),
            "off" | "false" => Some(0.0),
            _ => first.parse::<f32>().ok().filter(|v| v.is_finite()),
        };
        let Some(val) = parsed else {
            emit(
                world,
                ConsoleTone::Warn,
                format!("Usage: {name} <number> (range {min}..{max})"),
            );
            return;
        };
        shell.settings.set(name, val);
        shell
            .load_times
            .set_enabled(shell.settings.is_on("noolith.LoadTimes"));
        shell.save_settings();
        let current = shell.settings.get(name);
        emit(
            world,
            ConsoleTone::Info,
            format!("{name} = {current} ({label})"),
        );
    } else {
        let current = shell.settings.get(name);
        let range = if toggle {
            format!("0|1, default {default}")
        } else {
            format!("{min}..{max}, default {default}")
        };
        emit(
            world,
            ConsoleTone::Info,
            format!("{name} = {current} ({label}; {range})"),
        );
    }
}

fn cmd_data_root(world: &mut World, raw_args: &str) {
    let trimmed = raw_args.trim().trim_matches('"');
    if !trimmed.is_empty()
        && let Some(mut shell) = world.get_resource_mut::<Shell>()
    {
        shell.data_root = PathBuf::from(trimmed);
        menu::request_rescan(world);
    }
    if let Some(shell) = world.get_resource::<Shell>() {
        let path = shell.data_root.display().to_string();
        emit(
            world,
            ConsoleTone::Info,
            format!("noolith.DataRoot = {path}"),
        );
    }
}

fn cmd_levels(world: &mut World) {
    let Some((data_root, folders)) = world
        .get_resource::<Shell>()
        .map(|s| (s.data_root.clone(), s.settings.game_folders().to_vec()))
    else {
        return;
    };
    let converted = list_levels(&data_root);
    let mut by_game: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (game, lvl) in &converted {
        by_game.entry(game.clone()).or_default().push(lvl.clone());
    }
    if by_game.is_empty() {
        emit(
            world,
            ConsoleTone::Info,
            format!("No converted levels in {}.", data_root.display()),
        );
    } else {
        for (game, lvls) in &by_game {
            emit(
                world,
                ConsoleTone::Info,
                format!("  {game} ({}): {}", lvls.len(), lvls.join(", ")),
            );
        }
    }
    let detected = installs::installed_names(&installs::detect(&folders));
    let missing = unconverted(&data_root, &detected);
    if !missing.is_empty() {
        emit(
            world,
            ConsoleTone::Info,
            format!("Installed, not yet converted: {}", missing.join(", ")),
        );
    }
}

fn cmd_list_levels(world: &mut World) {
    let Some((game, game_dir)) = active_game_dir(world) else {
        cmd_levels(world);
        return;
    };
    let levels = list_game_levels(&game_dir);
    for lvl in &levels {
        emit(world, ConsoleTone::Info, format!("  {lvl}"));
    }
    emit(
        world,
        ConsoleTone::Info,
        format!("{} levels in {} ({game})", levels.len(), game_dir.display()),
    );
}

fn cmd_load_level(world: &mut World, args: &[String]) {
    if args.is_empty() {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.LoadLevel [game] <level>",
        );
        return;
    }
    let (game, level_name) = if args.len() > 1 {
        (args[0].to_ascii_lowercase(), args[1].to_ascii_lowercase())
    } else if let Some((current_game, _)) = active_game_dir(world) {
        (current_game, args[0].to_ascii_lowercase())
    } else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.LoadLevel <game> <level> (no game is open yet)",
        );
        return;
    };
    let Some(game_dir) = world.get_resource::<Shell>().map(|s| s.game_dir(&game)) else {
        return;
    };
    world.remove_resource::<LoadedSave>();
    world.insert_resource(LevelChoice {
        game: game.clone(),
        game_dir,
        level: level_name.clone(),
    });
    if let Some(mut next) = world.get_resource_mut::<NextState<AppState>>() {
        next.set(AppState::Loading);
    }
    emit(
        world,
        ConsoleTone::Info,
        format!("Noolith: loading {game} / {level_name}"),
    );
}

fn cmd_main_menu(world: &mut World, args: &[String]) {
    let in_playing = world
        .get_resource::<State<AppState>>()
        .is_some_and(|s| *s.get() == AppState::Playing);
    let arg = args.first().map(|s| s.to_ascii_lowercase());

    if in_playing {
        if let Some(scripts) = world.get_non_send::<Scripts>() {
            let core = scripts.engine.core();
            let want_on = match arg.as_deref() {
                Some("off" | "0") => false,
                Some("on" | "1") => true,
                _ => !core.is_main_menu_active(),
            };
            core.execute_console(if want_on {
                "main_menu on"
            } else {
                "main_menu off"
            });
        } else if let Some(mut gm) = world.get_resource_mut::<GameMenu>() {
            gm.open = !matches!(arg.as_deref(), Some("off" | "0"));
        }
        return;
    }

    if matches!(arg.as_deref(), Some("off" | "0")) {
        world.write_message(QueueUiCommand(
            noolith_game::game_ui::UiCommand::QuitToLauncher,
        ));
        return;
    }

    let chosen_game = match arg.as_deref() {
        Some(g) if g != "on" && g != "1" => Some(g.to_owned()),
        _ => active_game_dir(world).map(|(g, _)| g).or_else(|| {
            let shell = world.get_resource::<Shell>()?;
            list_levels(&shell.data_root)
                .into_iter()
                .map(|(g, _)| g)
                .find(|g| shell.game_dir(g).join("scripts").is_dir())
        }),
    };
    let Some(game) = chosen_game else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.MainMenu <game> (no scripted game selected)",
        );
        return;
    };
    let Some(game_dir) = world.get_resource::<Shell>().map(|s| s.game_dir(&game)) else {
        return;
    };
    world.write_message(OpenGameMainMenu { game, game_dir });
}

fn cmd_detect_games(world: &mut World) {
    let Some(folders) = world
        .get_resource::<Shell>()
        .map(|s| s.settings.game_folders().to_vec())
    else {
        return;
    };
    let found = installs::detect(&folders);
    if found.is_empty() {
        emit(
            world,
            ConsoleTone::Info,
            "Noolith: no S.T.A.L.K.E.R. installs found (add one with noolith.AddGame <folder>).",
        );
        return;
    }
    for inst in &found {
        emit(
            world,
            ConsoleTone::Info,
            format!(
                "  {:<16} {} — {}",
                inst.name(),
                installs::describe(inst),
                inst.root.display()
            ),
        );
    }
}

fn cmd_convert(world: &mut World, args: &[String]) {
    let Some(target) = args.first() else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=...]",
        );
        return;
    };
    let (request, warnings) = ConvertRequest::from_words(args[1..].iter().map(String::as_str));
    for warning in warnings {
        emit(world, ConsoleTone::Warn, format!("Noolith: {warning}"));
    }
    if let Some(shell) = world.get_resource::<Shell>() {
        shell.convert(target, request);
    }
}

fn cmd_add_game(world: &mut World, raw_args: &str, args: &[String]) {
    let folder = if args.len() == 1 {
        args[0].as_str()
    } else {
        raw_args.trim()
    };
    if folder.is_empty() {
        emit(world, ConsoleTone::Warn, "Usage: noolith.AddGame <folder>");
        return;
    }
    let outcome = world.get_resource_mut::<Shell>().map(|mut shell| {
        let res = installs::add_game_folder(&mut shell.settings, folder);
        if res.is_ok() {
            shell.save_settings();
        }
        res
    });
    let Some(outcome) = outcome else {
        return;
    };
    match outcome {
        Ok(name) => {
            menu::request_rescan(world);
            let msg = format!(
                "Noolith: added {folder} as {name}. Convert it with: noolith.Convert {name}"
            );
            if let Some(shell) = world.get_resource::<Shell>() {
                shell.report(&msg, false);
            }
            if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
                console.log(ConsoleTone::Info, msg);
            }
        }
        Err(error) => {
            let msg = format!("Noolith: {error}");
            if let Some(shell) = world.get_resource::<Shell>() {
                shell.report(&msg, true);
            }
            if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
                console.log(ConsoleTone::Warn, msg);
            }
        }
    }
}

fn cmd_remove_game(world: &mut World, raw_args: &str, args: &[String]) {
    let folder = if args.len() == 1 {
        args[0].as_str()
    } else {
        raw_args.trim()
    };
    if folder.is_empty() {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.RemoveGame <folder>",
        );
        return;
    }
    let removed = world.get_resource_mut::<Shell>().is_some_and(|mut shell| {
        let changed = shell.settings.remove_game_folder(folder);
        if changed {
            shell.save_settings();
        }
        changed
    });
    if removed {
        menu::request_rescan(world);
        emit(
            world,
            ConsoleTone::Info,
            format!("Noolith: removed {folder}"),
        );
    } else {
        emit(
            world,
            ConsoleTone::Warn,
            format!("Noolith: {folder} wasn't in the added game folders"),
        );
    }
}

fn cmd_fly(world: &mut World, args: &[String]) {
    let mut players = world.query::<&mut Player>();
    let Ok(mut player) = players.single_mut(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Fly needs a loaded level.",
        );
        return;
    };
    let on = args.first().map_or(!player.rules.flying, |a| {
        a != "0" && !a.eq_ignore_ascii_case("off")
    });
    player.rules.set_flying(on);
    let state = if player.rules.flying { "on" } else { "off" };
    emit(world, ConsoleTone::Info, format!("Noolith: flying {state}"));
}

fn cmd_noclip(world: &mut World, args: &[String]) {
    let mut players = world.query::<&mut Player>();
    let Ok(mut player) = players.single_mut(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Noclip needs a loaded level.",
        );
        return;
    };
    let on = args.first().map_or(!player.rules.noclip, |a| {
        a != "0" && !a.eq_ignore_ascii_case("off")
    });
    player.rules.set_noclip(on);
    let state = if player.rules.noclip { "on" } else { "off" };
    emit(world, ConsoleTone::Info, format!("Noolith: noclip {state}"));
}

fn cmd_goto(world: &mut World, args: &[String]) {
    let Some(target) = parse_goto(args) else {
        let current = {
            let mut players = world.query::<(&Player, &Transform)>();
            players.single(world).ok().map(|(player, place)| {
                let eyes = space::xray_position(
                    place.translation + Vec3::Y * player.rules.eye_above_middle(),
                );
                format!(
                    " (now at {:.1} {:.1} {:.1}, yaw {:.1}, pitch {:.1})",
                    eyes[0],
                    eyes[1],
                    eyes[2],
                    player.rules.yaw.to_degrees(),
                    player.rules.pitch.to_degrees()
                )
            })
        };
        emit(
            world,
            ConsoleTone::Info,
            format!(
                "Usage: noolith.Goto <x> <y> <z> [yaw] [pitch]{}",
                current.unwrap_or_default()
            ),
        );
        return;
    };
    let mut players = world.query::<(&mut Player, &mut Transform)>();
    let Ok((mut player, mut place)) = players.single_mut(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Goto needs a loaded level.",
        );
        return;
    };
    player.rules.waiting = false;
    player.rules.set_flying(true);
    let eye_bevy = space::from_xray_position(target.position);
    place.translation = eye_bevy - Vec3::Y * player.rules.eye_above_middle();
    if let Some(yaw) = target.yaw_deg {
        player.rules.yaw = yaw.to_radians();
    }
    if let Some(pitch) = target.pitch_deg {
        let max_pitch = 89.0f32.to_radians();
        player.rules.pitch = pitch.to_radians().clamp(-max_pitch, max_pitch);
    }
    emit(
        world,
        ConsoleTone::Info,
        format!(
            "Noolith: at {:.1} {:.1} {:.1}",
            target.position[0], target.position[1], target.position[2]
        ),
    );
}

fn cmd_time(world: &mut World, args: &[String]) {
    if !world.contains_resource::<LevelEnvironment>() {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Time needs a loaded level.",
        );
        return;
    }
    if let Some(arg) = args.first() {
        let formatted = if arg.contains(':') {
            arg.clone()
        } else {
            format!("{arg}:00")
        };
        let Some(seconds) = parse_game_time(&formatted) else {
            emit(world, ConsoleTone::Warn, "Usage: noolith.Time hh:mm");
            return;
        };
        if let Some(mut env) = world.get_resource_mut::<LevelEnvironment>() {
            env.set_time_of_day(seconds);
        }
        if let Some(scripts) = world.get_non_send::<Scripts>() {
            scripts.clock.set_time_of_day(seconds);
        }
    }
    let desc = world
        .get_resource::<LevelEnvironment>()
        .map(LevelEnvironment::describe)
        .unwrap_or_default();
    emit(world, ConsoleTone::Info, format!("Noolith: time {desc}"));
}

fn cmd_weather(world: &mut World, args: &[String]) {
    let Some(mut env) = world.get_resource_mut::<LevelEnvironment>() else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Weather needs a loaded level.",
        );
        return;
    };
    if let Some(name) = args.first() {
        if env.set_weather(name) {
            let desc = env.describe();
            emit(world, ConsoleTone::Info, format!("Noolith: weather {desc}"));
            return;
        }
        let unknown = name.clone();
        let list = env.weathers().join(", ");
        let current = env.weather_name().to_owned();
        emit(
            world,
            ConsoleTone::Warn,
            format!("Noolith: no weather '{unknown}'."),
        );
        emit(
            world,
            ConsoleTone::Info,
            format!("Noolith: weathers: {list} (current: {current})"),
        );
    } else {
        let list = env.weathers().join(", ");
        let current = env.weather_name().to_owned();
        emit(
            world,
            ConsoleTone::Info,
            format!("Noolith: weathers: {list} (current: {current})"),
        );
    }
}

fn camera_pose(world: &mut World) -> Option<(Vec3, Vec3)> {
    let mut cams = world.query_filtered::<&Transform, (With<Camera3d>, With<LevelPart>)>();
    if let Ok(cam) = cams.single(world) {
        return Some((cam.translation, *cam.forward()));
    }
    let mut players = world.query::<(&Player, &Transform)>();
    players.single(world).ok().map(|(player, place)| {
        (
            place.translation + Vec3::Y * player.rules.eye_above_middle(),
            space::xray_direction(player.rules.view()),
        )
    })
}

fn cmd_play_sound(world: &mut World, args: &[String]) {
    let Some(sound_name) = args.first() else {
        emit(world, ConsoleTone::Warn, "Usage: noolith.PlaySound <path>");
        return;
    };
    let at = camera_pose(world).map(|(eye, fwd)| eye + fwd * 2.0);
    world.write_message(PlaySound {
        sound: sound_name.clone(),
        at,
        volume: 1.0,
        pitch: 1.0,
        looped: false,
        parent: None,
        distances: None,
    });
}

fn cmd_sound_env(world: &mut World) {
    let feet = {
        let mut players = world.query::<(&Player, &Transform)>();
        players
            .single(world)
            .ok()
            .map(|(p, t)| t.translation - Vec3::Y * p.rules.half_height())
    };
    let Some(feet) = feet else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.SoundEnv works while playing.",
        );
        return;
    };
    let desc = sound::describe_sound_env(world, feet);
    emit(world, ConsoleTone::Info, desc);
}

fn resolve_ntex_path(game_dir: &Path, raw: &str) -> Option<(String, PathBuf)> {
    let key = texture_key(raw)?;
    let direct = game_dir.join(format!("{key}.ntex"));
    if direct.is_file() {
        return Some((key, direct));
    }
    if !key.starts_with("textures/") {
        let under = game_dir.join(format!("textures/{key}.ntex"));
        if under.is_file() {
            return Some((format!("textures/{key}"), under));
        }
    }
    Some((key, direct))
}

fn cmd_show_texture(world: &mut World, args: &[String]) {
    let clear = args.is_empty()
        || args[0].eq_ignore_ascii_case("off")
        || args[0].eq_ignore_ascii_case("none")
        || args[0] == "0";
    if clear {
        if let Some(mut shown) = world.get_resource_mut::<ShownTexture>() {
            shown.image = None;
            shown.label.clear();
            shown.revision = shown.revision.wrapping_add(1);
        }
        return;
    }

    let Some((_, game_dir)) = active_game_dir(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.ShowTexture needs an active game or loaded level.",
        );
        return;
    };
    let Some((label, path)) = resolve_ntex_path(&game_dir, &args[0]) else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.ShowTexture <path> [alpha]",
        );
        return;
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(err) => {
            emit(
                world,
                ConsoleTone::Warn,
                format!("Texture {}: {err}", path.display()),
            );
            return;
        }
    };
    let decoded = match decode_ntex(&bytes) {
        Ok(d) => d,
        Err(err) => {
            emit(world, ConsoleTone::Warn, format!("Texture {label}: {err}"));
            return;
        }
    };
    let alpha = args
        .get(1)
        .is_some_and(|a| a.eq_ignore_ascii_case("alpha") || a == "1");
    let mut rgba = Vec::with_capacity(decoded.bgra.len());
    for px in decoded.bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[px[2], px[1], px[0], if alpha { px[3] } else { 255 }]);
    }
    let format = if decoded.srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let image = Image::new(
        Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        format,
        RenderAssetUsages::all(),
    );
    let Some(handle) = world
        .get_resource_mut::<Assets<Image>>()
        .map(|mut images| images.add(image))
    else {
        return;
    };
    if let Some(mut shown) = world.get_resource_mut::<ShownTexture>() {
        shown.label = label.clone();
        shown.width = decoded.width;
        shown.height = decoded.height;
        shown.alpha = alpha;
        shown.image = Some(handle);
        shown.revision = shown.revision.wrapping_add(1);
    }
    emit(
        world,
        ConsoleTone::Info,
        format!(
            "Noolith: showing {label} ({}x{})",
            decoded.width, decoded.height
        ),
    );
}

fn cmd_test_textures(world: &mut World, args: &[String]) {
    let Some((_, game_dir)) = active_game_dir(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.TestTextures needs an active game or loaded level.",
        );
        return;
    };
    let filter = args.first().map_or("", String::as_str);
    let progress = world.get_resource::<Shell>().map(|s| s.progress.clone());
    let audit = audit_textures(&game_dir, filter, progress.as_deref());
    if audit.loaded == 0 && audit.failed == 0 && audit.skipped == 0 {
        emit(
            world,
            ConsoleTone::Warn,
            format!("No matching .ntex files in {}.", game_dir.display()),
        );
    } else {
        let tone = if audit.failed > 0 {
            ConsoleTone::Warn
        } else {
            ConsoleTone::Info
        };
        emit(world, tone, format!("Noolith: {}", audit.summary()));
    }
}

type StaticModelParams = (
    Commands<'static, 'static>,
    ResMut<'static, Assets<Mesh>>,
    ResMut<'static, Assets<Image>>,
    MaterialAssets<'static>,
);

fn cmd_spawn_model(world: &mut World, args: &[String]) {
    let Some(model_arg) = args.first() else {
        emit(world, ConsoleTone::Warn, "Usage: noolith.SpawnModel <path>");
        return;
    };
    let Some((_, game_dir)) = active_game_dir(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.SpawnModel needs a loaded level.",
        );
        return;
    };
    let Some((eye, fwd)) = camera_pose(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.SpawnModel needs a loaded level.",
        );
        return;
    };
    let loaded = match scene::load_static_model(&game_dir, model_arg) {
        Ok(m) => m,
        Err(err) => {
            emit(world, ConsoleTone::Warn, format!("Noolith: {err}"));
            return;
        }
    };
    for problem in &loaded.problems {
        warn!("Noolith: {problem}");
    }
    let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::NEG_Z);
    let place = Transform::from_translation(eye + fwd * 3.0).looking_to(-flat, Vec3::Y);
    let (draw, raster) = match (
        world.get_resource::<Shell>(),
        world.get_resource::<Rendering>(),
    ) {
        (Some(shell), Some(&rendering)) => {
            (level::draw_settings(shell, rendering), rendering.raster)
        }
        _ => return,
    };

    let mut state: SystemState<StaticModelParams> = SystemState::new(world);
    let Ok((mut commands, mut meshes, mut images, mut mat_assets)) = state.get_mut(world) else {
        return;
    };
    let mesh_handles: Vec<Handle<Mesh>> =
        loaded.meshes.into_iter().map(|m| meshes.add(m)).collect();
    let img_handles: Vec<Handle<Image>> =
        loaded.images.into_iter().map(|i| images.add(i)).collect();
    let drawn_looks: Vec<_> = loaded
        .looks
        .iter()
        .map(|look| materials::draw(look, &img_handles, &draw, &mut mat_assets))
        .collect();
    let root = commands
        .spawn((
            place,
            Visibility::default(),
            LevelPart,
            DespawnOnExit(AppState::Playing),
        ))
        .id();
    for (mesh_idx, look_idx) in loaded.parts {
        let drawn = &drawn_looks[look_idx];
        let mesh = mesh_handles[mesh_idx].clone();
        let mut child = commands.spawn((Mesh3d(mesh.clone()), Transform::IDENTITY));
        match &drawn.raster {
            Raster::Standard(m) => child.insert(MeshMaterial3d(m.clone())),
            Raster::Surface(m) => child.insert(MeshMaterial3d(m.clone())),
            Raster::Terrain(m) => child.insert(MeshMaterial3d(m.clone())),
            Raster::Water(m) => child.insert(MeshMaterial3d(m.clone())),
        };
        if !drawn.casts_shadows {
            child.insert(NotShadowCaster);
        }
        let traces_self = drawn.traces_itself();
        let traced_mat = drawn
            .traced
            .as_ref()
            .filter(|_| !raster && !traces_self)
            .cloned();
        if !raster && traces_self && drawn.traced.is_some() {
            child.insert(RaytracingMesh3d(mesh.clone()));
        }
        let child_id = child.id();
        commands.entity(root).add_child(child_id);
        if let Some(traced) = traced_mat {
            let stand_in = commands
                .spawn((
                    RaytracingMesh3d(mesh),
                    MeshMaterial3d(traced),
                    Transform::IDENTITY,
                ))
                .id();
            commands.entity(root).add_child(stand_in);
        }
    }
    state.apply(world);
    emit(
        world,
        ConsoleTone::Info,
        format!("Spawned {} ({} triangles)", loaded.key, loaded.triangles),
    );
}

fn cmd_spawn_character(world: &mut World, args: &[String]) {
    let Some(model_arg) = args.first() else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.SpawnCharacter <model> [motion]",
        );
        return;
    };
    let motion = args.get(1).map_or("", String::as_str);
    let Some((_, game_dir)) = active_game_dir(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.SpawnCharacter needs a loaded level.",
        );
        return;
    };
    let player_feet_and_fwd = {
        let mut players = world.query::<(&Player, &Transform)>();
        players.single(world).ok().map(|(p, t)| {
            let feet = t.translation - Vec3::Y * p.rules.half_height();
            let fwd = space::xray_direction(p.rules.forward());
            (feet, fwd)
        })
    };
    let Some((feet, fwd)) = player_feet_and_fwd else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.SpawnCharacter needs a loaded level.",
        );
        return;
    };
    let Some(draw) = world
        .get_resource::<Shell>()
        .zip(world.get_resource::<Rendering>())
        .map(|(shell, &r)| level::draw_settings(shell, r))
    else {
        return;
    };

    let key = model_key(model_arg);
    let place = Transform::from_translation(feet + fwd * 3.0).looking_to(-fwd, Vec3::Y);
    let mut state: SystemState<(Commands, ResMut<RuntimeModels>, ModelAssets)> =
        SystemState::new(world);
    let spawned_ok =
        if let Ok((mut commands, mut runtime_models, mut assets)) = state.get_mut(world) {
            if let Some(model) = runtime_models.get(&game_dir, &key, "character", &mut assets) {
                let mut animator =
                    Animator::new(model.scene.skeleton.clone(), model.scene.sets.clone());
                animator.play_or_idle(motion);
                let (entity, _) = models::spawn_runtime(
                    &mut commands,
                    &model,
                    animator,
                    Placing {
                        place,
                        shadows: true,
                        hold_root: false,
                        hidden: &[],
                    },
                    &draw,
                    &mut assets.materials,
                );
                commands.entity(entity).insert((
                    SpawnedCharacter,
                    LevelPart,
                    DespawnOnExit(AppState::Playing),
                ));
                true
            } else {
                false
            }
        } else {
            false
        };
    state.apply(world);
    if spawned_ok {
        emit(
            world,
            ConsoleTone::Info,
            format!("Noolith: spawned character {key}"),
        );
    } else {
        emit(
            world,
            ConsoleTone::Warn,
            format!("Noolith: couldn't load character {key}"),
        );
    }
}

fn cmd_play_motion(world: &mut World, args: &[String]) {
    let Some(motion) = args.first() else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.PlayMotion <motion>",
        );
        return;
    };
    let mut query = world.query_filtered::<&mut AnimatedModel, With<SpawnedCharacter>>();
    let mut played = 0usize;
    for mut model in query.iter_mut(world) {
        if model.animator.play(motion) {
            played += 1;
        }
    }
    emit(
        world,
        ConsoleTone::Info,
        format!("Noolith: {played} models playing {motion}"),
    );
}

fn cmd_play_particles(world: &mut World, args: &[String]) {
    let Some(effect) = args.first() else {
        emit(
            world,
            ConsoleTone::Warn,
            "Usage: noolith.PlayParticles <name>",
        );
        return;
    };
    let Some((_, game_dir)) = active_game_dir(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.PlayParticles needs a loaded level.",
        );
        return;
    };
    let Some((eye, fwd)) = camera_pose(world) else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.PlayParticles needs a loaded level.",
        );
        return;
    };
    let exists = ParticleCache::of(world, &game_dir)
        .is_some_and(|lib| lib.find_effect(effect).is_some() || lib.find_group(effect).is_some());
    if !exists {
        emit(
            world,
            ConsoleTone::Warn,
            format!("Noolith: no particle effect or group {effect}"),
        );
        return;
    }
    let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::NEG_Z);
    world.write_message(PlayParticles::at(
        effect,
        Transform::from_translation(eye + flat * 4.0),
    ));
}

fn cmd_clear_cache(world: &mut World) {
    if let Some(mut models) = world.get_resource_mut::<RuntimeModels>() {
        models.clear();
    }
    sound::clear_cache(world);
    if let Some(mut ui_tex) = world.get_resource_mut::<UiTextures>() {
        ui_tex.clear();
    }
    if let Some(cache) = world.get_resource::<ParticleCache>() {
        cache.clear();
    }
    if let Some(mut assets) = world.get_resource_mut::<ParticleAssets>() {
        assets.clear();
    }
    emit(world, ConsoleTone::Info, "Noolith: caches cleared");
}

fn cmd_lua(world: &mut World, raw_args: &str) {
    if raw_args.is_empty() {
        emit(world, ConsoleTone::Warn, "Usage: noolith.Lua <code>");
        return;
    }
    let Some(scripts) = world.get_non_send::<Scripts>() else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.Lua needs a running script engine (load a scripted level or open its Main menu).",
        );
        return;
    };
    let printed = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = Rc::clone(&printed);
    let previous = scripts
        .engine
        .print_handler
        .borrow_mut()
        .replace(Rc::new(move |line: &str| {
            sink.borrow_mut().push(line.to_owned());
        }));
    let outcome = scripts.engine.run_string(raw_args);
    *scripts.engine.print_handler.borrow_mut() = previous;

    let lines = std::mem::take(&mut *printed.borrow_mut());
    for line in lines {
        emit(world, ConsoleTone::Info, line);
    }
    match outcome {
        Ok(results) => {
            if !results.is_empty() {
                emit(world, ConsoleTone::Info, results.join("\t"));
            }
        }
        Err(err) => emit(world, ConsoleTone::Warn, err),
    }
}

fn cmd_check_scripts(world: &mut World, args: &[String]) {
    let run_top = args.first().is_some_and(|a| a.eq_ignore_ascii_case("run"));
    let Some(scripts) = world.get_non_send::<Scripts>() else {
        emit(
            world,
            ConsoleTone::Warn,
            "noolith.CheckScripts needs a running script engine.",
        );
        return;
    };
    let names = scripts.engine.script_names();
    if names.is_empty() {
        let dir = scripts.engine.data_dir().to_owned();
        emit(
            world,
            ConsoleTone::Warn,
            format!("No scripts in {dir}/scripts (convert the game first)."),
        );
        return;
    }
    let mut errors = Vec::new();
    for name in &names {
        let res = if run_top {
            scripts.engine.run_script(name)
        } else {
            scripts.engine.compile_script(name)
        };
        if let Err(err) = res {
            errors.push(err);
        }
    }
    let total = names.len();
    let failed = errors.len();
    for err in errors {
        emit(world, ConsoleTone::Warn, err);
    }
    emit(
        world,
        if failed > 0 {
            ConsoleTone::Warn
        } else {
            ConsoleTone::Info
        },
        format!(
            "{total} scripts {}, {failed} with errors.",
            if run_top { "run" } else { "compiled" }
        ),
    );
}

fn cmd_script_report(world: &mut World) {
    let (status, missing) = scripts::describe_scripts(world);
    emit(world, ConsoleTone::Info, format!("Scripts: {status}"));
    if !missing.is_empty() {
        emit(
            world,
            ConsoleTone::Info,
            format!(
                "Not ported yet, in the order the scripts first used them ({}): {}",
                missing.len(),
                missing.join(", ")
            ),
        );
    }
}

fn cmd_script_profile_now(world: &mut World, args: &[String]) {
    let seconds = args
        .first()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|s| s.is_finite())
        .map_or(10.0, |s| s.max(1.0));
    let started = match world.get_non_send::<Scripts>() {
        None => {
            emit(
                world,
                ConsoleTone::Warn,
                "Script profile: no game running (load a scripted level first)",
            );
            return;
        }
        Some(scripts) if scripts.engine.is_profiling() => {
            emit(
                world,
                ConsoleTone::Info,
                "Script profile: one is already running",
            );
            return;
        }
        Some(scripts) => {
            scripts.engine.start_profile(1);
            true
        }
    };
    if started {
        if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
            console.active_profile = Some(ActiveScriptProfile {
                remaining: seconds,
                duration: f64::from(seconds),
                frames: 0,
            });
        }
        emit(
            world,
            ConsoleTone::Info,
            format!("Script profile: {seconds:.0} s of play"),
        );
    }
}

fn cmd_alife_report(world: &mut World) {
    let desc = world
        .get_non_send::<Scripts>()
        .map(|s| s.engine.describe_alife());
    let Some(desc) = desc else {
        emit(
            world,
            ConsoleTone::Info,
            "A-Life: no game running (load a scripted level first)",
        );
        return;
    };
    let online = world
        .get_resource::<People>()
        .map_or(0, People::online_count);
    emit(
        world,
        ConsoleTone::Info,
        format!("A-Life: {desc}; {online} shown on the level"),
    );
}

fn cmd_key(world: &mut World, args: &[String]) {
    let Some(raw) = args.first() else {
        emit(world, ConsoleTone::Warn, "Usage: noolith.Key <key>");
        return;
    };
    let upper = raw.to_ascii_uppercase();
    let stripped = upper.strip_prefix("DIK_").unwrap_or(&upper);
    let dik = key_code_from_name(stripped);
    if dik == 0 {
        emit(
            world,
            ConsoleTone::Warn,
            format!("Unknown X-Ray key '{raw}'."),
        );
        return;
    }
    game::press_dik(world, dik);
}

fn cmd_ui_quads(world: &mut World) {
    let counts = world.get_non_send::<Scripts>().and_then(|scripts| {
        let core = scripts.engine.core();
        if !core.has_ui_context() {
            return None;
        }
        let ctx = core.ui_context();
        let quads = &ctx.borrow().draw.quads;
        let mut by_tex: BTreeMap<String, usize> = BTreeMap::new();
        for q in quads {
            let tex = if q.texture.is_empty() {
                "$white".to_owned()
            } else {
                q.texture.clone()
            };
            *by_tex.entry(tex).or_default() += 1;
        }
        Some((quads.len(), by_tex))
    });
    let Some((total, by_tex)) = counts else {
        emit(
            world,
            ConsoleTone::Info,
            "UI quads: 0 (no active UI context)",
        );
        return;
    };
    emit(
        world,
        ConsoleTone::Info,
        format!("UI quads: {total} across {} textures", by_tex.len()),
    );
    for (tex, count) in by_tex {
        emit(world, ConsoleTone::Info, format!("  {count:>5}  {tex}"));
    }
}

fn cmd_shot(world: &mut World, args: &[String]) {
    let shot = parse_shot(args);
    let path = match shot.name {
        Some(name) => {
            let p = PathBuf::from(&name);
            if p.extension().is_some() {
                if p.parent().is_some_and(|d| !d.as_os_str().is_empty()) {
                    p
                } else {
                    PathBuf::from("Screenshots").join(p)
                }
            } else {
                PathBuf::from("Screenshots").join(format!("{name}.png"))
            }
        }
        None => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let prefix = world
                .get_resource::<LevelChoice>()
                .map_or_else(|| "menu".to_owned(), |c| format!("{}_{}", c.game, c.level));
            PathBuf::from("Screenshots").join(format!("{prefix}_{stamp}.png"))
        }
    };
    request_shot(world, path.clone(), shot.delay, false);
    emit(
        world,
        ConsoleTone::Info,
        if shot.delay > 0.0 {
            format!(
                "Noolith: screenshot queued in {:.1} s -> {}",
                shot.delay,
                path.display()
            )
        } else {
            format!("Noolith: screenshot -> {}", path.display())
        },
    );
}

fn cmd_later(world: &mut World, raw_args: &str) {
    match parse_later(raw_args) {
        Ok((seconds, command)) => {
            enqueue_later(world, seconds, command.clone());
            emit(
                world,
                ConsoleTone::Info,
                format!("Noolith: in {seconds:.1} s -> {command}"),
            );
        }
        Err(usage) => emit(world, ConsoleTone::Warn, usage),
    }
}

fn cmd_end_play(world: &mut World, args: &[String]) {
    let ep = parse_end_play(args);
    if ep.delay <= 0.0 {
        if ep.quit {
            world.write_message(AppExit::Success);
        } else if let Some(mut next) = world.get_resource_mut::<NextState<AppState>>() {
            next.set(AppState::Menu);
        }
    } else if let Some(mut console) = world.get_resource_mut::<ConsoleState>() {
        console.end_play = Some((ep.delay, ep.quit));
        let action = if ep.quit { "quitting" } else { "ending play" };
        console.log(
            ConsoleTone::Info,
            format!("Noolith: {action} in {:.1} s", ep.delay),
        );
    }
}

fn cmd_test(world: &mut World, args: &[String]) {
    let spec = match parse_test_args(args) {
        Ok(spec) => spec,
        Err(err) => {
            emit(world, ConsoleTone::Warn, err);
            return;
        }
    };
    match start_test_sequence(world, spec) {
        Ok(msg) => emit(world, ConsoleTone::Info, msg),
        Err(err) => emit(world, ConsoleTone::Warn, format!("Noolith: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;
    use noolith_data::texture::{
        NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, write_ntex,
    };

    fn test_app(data_root: PathBuf) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<Image>()
            .init_state::<AppState>()
            .insert_resource(Shell::new(None, data_root))
            .add_plugins(ConsolePlugin);
        app
    }

    #[test]
    fn console_executes_cvars_later_fly_goto_and_endplay() {
        use noolith_game::player::Player as PlayerRules;
        let mut app = test_app(PathBuf::from("/tmp/noolith-console-test"));
        app.world_mut()
            .spawn((Player::new(PlayerRules::default()), Transform::IDENTITY));
        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::Playing);
        app.update();

        enqueue_command(app.world_mut(), "noolith.FOV 95");
        enqueue_command(app.world_mut(), "noolith.Fly 1");
        enqueue_command(app.world_mut(), "noolith.Goto 10 4 -20 90 -15");
        enqueue_command(app.world_mut(), "noolith.Later 0.01 noolith.Noclip 1");
        app.update();

        assert_eq!(
            app.world().resource::<Shell>().settings.get("noolith.FOV"),
            95.0
        );
        assert!(
            app.world()
                .resource::<ConsoleState>()
                .lines()
                .iter()
                .any(|(line, _)| line.contains("noolith.FOV = 95"))
        );
        {
            let mut q = app.world_mut().query::<(&Player, &Transform)>();
            let (player, _) = q.single(app.world()).unwrap();
            assert!(player.rules.flying);
            assert!(!player.rules.noclip);
            assert!((player.rules.yaw.to_degrees() - 90.0).abs() < 1e-3);
            assert!((player.rules.pitch.to_degrees() + 15.0).abs() < 1e-3);
        }

        // Advance past the 10 ms `Later` delay.
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update();
        app.update();
        {
            let mut q = app.world_mut().query::<&Player>();
            let player = q.single(app.world()).unwrap();
            assert!(player.rules.noclip);
        }

        enqueue_command(app.world_mut(), "noolith.EndPlay");
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::Menu
        );
    }

    #[test]
    fn show_texture_loads_and_clears_ntex_preview() {
        let dir = std::env::temp_dir().join(format!("noolith-show-tex-{}", std::process::id()));
        let game_dir = dir.join("test_game");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(game_dir.join("textures/wood")).unwrap();

        let img = TextureImage {
            format: PixelFormat::Rgba8,
            kind: TextureKind::Texture2D,
            width: 4,
            height: 2,
            depth: 1,
            faces: 1,
            has_alpha: true,
            mips: vec![NtexMip {
                width: 4,
                height: 2,
                depth: 1,
                reserved: 0,
                data_size: 32,
            }],
            data: vec![200; 32],
            ..TextureImage::default()
        };
        std::fs::write(
            game_dir.join("textures/wood/plank.ntex"),
            write_ntex(&img, TextureRole::Diffuse),
        )
        .unwrap();

        let mut app = test_app(dir.clone());
        app.world_mut().insert_resource(LevelChoice {
            game: "test_game".to_owned(),
            game_dir,
            level: "test".to_owned(),
        });

        enqueue_command(app.world_mut(), "noolith.ShowTexture wood\\plank alpha");
        app.update();
        {
            let shown = app.world().resource::<ShownTexture>();
            assert!(shown.image.is_some());
            assert_eq!((shown.width, shown.height, shown.alpha), (4, 2, true));
        }

        enqueue_command(app.world_mut(), "noolith.ShowTexture off");
        app.update();
        assert!(app.world().resource::<ShownTexture>().image.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
