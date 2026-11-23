//! Plain-Rust rules for the game's own UI: the port of what
//! `SNoolithGameUi` and `UNoolithGameUiSubsystem` (Unreal's NoolithGameUi.cpp)
//! and `UNoolithScriptSubsystem::PersonInView` (NoolithScripting.cpp), on the
//! `unreal-last` branch, did without Unreal's widgets or world.
//!
//! - [`build_quad_batches`] turns the UI core's [`DrawQuad`] list into
//!   textured vertex and index buffers grouped by texture, blend mode and
//!   scissor rectangle, with 90-degree UV quarter-turns, clockwise rotation
//!   about each quad's centre, mirrored whole-texture UVs, and sRGB-to-linear
//!   vertex colours;
//! - [`scissor_pixels`] scales a UI scissor rectangle (`1024x768`) to pixels
//!   within a camera's viewport;
//! - [`parse_console_command`] and [`new_game_level`] decode the console
//!   commands the scripted menus issue (`start server(...)`, `save`, `load`,
//!   `load_last_save`, `disconnect`, `quit`);
//! - [`usable_in_view`] picks the person, corpse, stash or scripted object in
//!   front of the player for talking, searching or using;
//! - [`MenuMusic`] and [`DeathMenuTimer`] drive the main menu's track list and
//!   the pause before the menu opens after the actor dies.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use noolith_data::ui::core::{
    BASE_HEIGHT, BASE_WIDTH, Color, DrawQuad, Rect, color_a, color_b, color_g, color_r,
};

use crate::environment::Dice;

/// Seconds after the actor dies before the game's main menu opens on its own
/// (`NoolithGameUi.cpp`: `DeadFor > 4.0f`).
pub const DEATH_MENU_DELAY: f32 = 4.0;

/// How far in front of the eye a person, corpse or stash can be talked to or
/// searched (m), matching `PersonInView(..., 200.0f)` plus its 60 cm margin.
pub const USE_REACH: f32 = 2.0;
const USE_MARGIN: f32 = 0.6;
/// Minimum cosine of the angle from the view line (~25.8 degrees).
const USE_MIN_DOT: f32 = 0.9;

/// One corner of a UI quad in the 1024x768 UI space, with texture coordinates
/// and linear RGBA colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuadVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Consecutive UI quads drawn with one bind group, pipeline and scissor
/// rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct QuadBatch {
    pub texture_id: u32,
    pub additive: bool,
    /// Scissor rectangle in 1024x768 UI units, or `None` when unclipped.
    pub scissor: Option<Rect>,
    /// Range of indices in the index buffer (`6 * quad_count`).
    pub indices: Range<u32>,
}

/// Converts one 8-bit sRGB channel to linear light (IEC 61966-2-1).
pub fn srgb_u8_to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts X-Ray's `0xAARRGGBB` colour to linear RGBA `[r, g, b, a]`.
pub fn argb_to_linear(color: Color) -> [f32; 4] {
    [
        srgb_u8_to_linear(color_r(color) as u8),
        srgb_u8_to_linear(color_g(color) as u8),
        srgb_u8_to_linear(color_b(color) as u8),
        color_a(color) as f32 / 255.0,
    ]
}

/// Builds the vertex buffer, index buffer and draw batches for a frame's UI
/// quads (`SNoolithGameUi::OnPaint`). `resolve_texture` returns the caller's
/// `texture_id` and texel dimensions `[width, height]` for a texture name, or
/// `None` when the texture does not exist.
pub fn build_quad_batches(
    quads: &[DrawQuad],
    mut resolve_texture: impl FnMut(&str) -> Option<(u32, [f32; 2])>,
) -> (Vec<QuadVertex>, Vec<u32>, Vec<QuadBatch>) {
    let mut vertices = Vec::with_capacity(quads.len() * 4);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    let mut batches: Vec<QuadBatch> = Vec::new();

    for quad in quads {
        let Some((texture_id, [tex_w, tex_h])) = resolve_texture(&quad.texture) else {
            continue;
        };
        let tex_w = tex_w.max(1.0);
        let tex_h = tex_h.max(1.0);
        let scissor = quad.clipped.then_some(quad.scissor);

        // `texels` of (0, 0, -1, -1) means the whole texture; mirroring swaps
        // x1/x2 or y1/y2, so negative coordinates on either side flip 0..1.
        let (u1, u2) = if quad.texels.x1 < 0.0 || quad.texels.x2 < 0.0 {
            if quad.texels.x1 < quad.texels.x2 {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            }
        } else {
            (quad.texels.x1 / tex_w, quad.texels.x2 / tex_w)
        };
        let (v1, v2) = if quad.texels.y1 < 0.0 || quad.texels.y2 < 0.0 {
            if quad.texels.y1 < quad.texels.y2 {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            }
        } else {
            (quad.texels.y1 / tex_h, quad.texels.y2 / tex_h)
        };

        // Corners clockwise from top-left in 1024x768 UI space.
        let mut corners = [
            [quad.screen.x1, quad.screen.y1],
            [quad.screen.x2, quad.screen.y1],
            [quad.screen.x2, quad.screen.y2],
            [quad.screen.x1, quad.screen.y2],
        ];
        if quad.angle != 0.0 {
            let cx = (quad.screen.x1 + quad.screen.x2) * 0.5;
            let cy = (quad.screen.y1 + quad.screen.y2) * 0.5;
            let (sin, cos) = quad.angle.sin_cos();
            for corner in &mut corners {
                let dx = corner[0] - cx;
                let dy = corner[1] - cy;
                corner[0] = cx + dx * cos - dy * sin;
                corner[1] = cy + dx * sin + dy * cos;
            }
        }
        let uvs = [[u1, v1], [u2, v1], [u2, v2], [u1, v2]];
        let turn = quad.turn.rem_euclid(4) as usize;
        let color = argb_to_linear(quad.color);

        let first = vertices.len() as u32;
        for (corner_index, &position) in corners.iter().enumerate() {
            // Turned clockwise by `turn` quarters: corner `k` shows the
            // texture's corner `k - turn`.
            let uv = uvs[(corner_index + 4 - turn) % 4];
            vertices.push(QuadVertex {
                position,
                uv,
                color,
            });
        }
        let index_start = indices.len() as u32;
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
        let index_end = indices.len() as u32;

        if let Some(last) = batches.last_mut().filter(|last| {
            last.texture_id == texture_id
                && last.additive == quad.additive
                && last.scissor == scissor
        }) {
            last.indices.end = index_end;
        } else {
            batches.push(QuadBatch {
                texture_id,
                additive: quad.additive,
                scissor,
                indices: index_start..index_end,
            });
        }
    }

    (vertices, indices, batches)
}

/// Scales a UI scissor rectangle (`0..1024`, `0..768`) into pixel `[x, y, w, h]`
/// clamped to `viewport` `[vx, vy, vw, vh]` and `target_size` `[tw, th]`.
/// Returns `None` when the clipped area has zero width or height.
pub fn scissor_pixels(
    scissor: Rect,
    viewport: [u32; 4],
    target_size: [u32; 2],
) -> Option<[u32; 4]> {
    if scissor.x2 <= scissor.x1 || scissor.y2 <= scissor.y1 {
        return None;
    }
    let [vx, vy, vw, vh] = viewport;
    let [tw, th] = target_size;
    let max_x = vx.saturating_add(vw).min(tw);
    let max_y = vy.saturating_add(vh).min(th);
    if vx >= max_x || vy >= max_y {
        return None;
    }
    let scale_x = vw as f32 / BASE_WIDTH;
    let scale_y = vh as f32 / BASE_HEIGHT;
    let x1 = (vx as f32 + scissor.x1.max(0.0) * scale_x)
        .round()
        .clamp(vx as f32, max_x as f32) as u32;
    let y1 = (vy as f32 + scissor.y1.max(0.0) * scale_y)
        .round()
        .clamp(vy as f32, max_y as f32) as u32;
    let x2 = (vx as f32 + scissor.x2.min(BASE_WIDTH) * scale_x)
        .round()
        .clamp(x1 as f32, max_x as f32) as u32;
    let y2 = (vy as f32 + scissor.y2.min(BASE_HEIGHT) * scale_y)
        .round()
        .clamp(y1 as f32, max_y as f32) as u32;
    let (w, h) = (x2.saturating_sub(x1), y2.saturating_sub(y1));
    (w > 0 && h > 0).then_some([x1, y1, w, h])
}

/// The starting level of a new game (`UNoolithGameUiSubsystem::NewGameLevel`):
/// Cordon in Shadow of Chernobyl, the Great Swamps in Clear Sky, and Zaton in
/// Call of Pripyat and Anomaly.
pub fn new_game_level(game: &str) -> &'static str {
    let lower = game.to_ascii_lowercase();
    if lower.starts_with("soc") {
        "l01_escape"
    } else if lower.starts_with("cs") {
        "marsh"
    } else {
        "zaton"
    }
}

/// A console command from the game's UI or scripts that the front end acts on
/// (`UNoolithGameUiSubsystem::OnConsole` and `RunPending`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiCommand {
    /// `"start server(all/single/alife/new)..."`: start a new game.
    NewGame,
    /// `"save <name>"`: write a saved game of the running level.
    SaveGame(String),
    /// `"load <name>"` or `"start server(<name>/single/alife/load)..."`.
    LoadGame(String),
    /// `"load_last_save"`: load the newest saved game for this game.
    LoadLastSave,
    /// `"quit"`: leave the game's menu or level back to Noolith's launcher.
    QuitToLauncher,
    /// A command acknowledged so the engine doesn't report it missing
    /// (`disconnect`, `vid_restart`, `snd_restart`, `cfg_save`).
    Ignored,
}

/// Parses a console command issued by the scripts or UI, or `None` if it isn't
/// one the UI host handles.
pub fn parse_console_command(command: &str) -> Option<UiCommand> {
    let text = command.trim();
    if text.starts_with("start ") {
        if let Some((_, after)) = text.split_once("server(")
            && let Some((inside, _)) = after.split_once(')')
        {
            let parts: Vec<&str> = inside.split('/').filter(|p| !p.is_empty()).collect();
            if parts.len() >= 4 && parts[3] == "load" {
                return Some(UiCommand::LoadGame(parts[0].trim().to_owned()));
            }
        }
        return Some(UiCommand::NewGame);
    }
    if let Some(rest) = text.strip_prefix("save ") {
        return Some(UiCommand::SaveGame(rest.trim().to_owned()));
    }
    if text == "load_last_save" || text.starts_with("load_last_save ") {
        return Some(UiCommand::LoadLastSave);
    }
    if let Some(rest) = text.strip_prefix("load ") {
        return Some(UiCommand::LoadGame(rest.trim().to_owned()));
    }
    if text == "quit" {
        return Some(UiCommand::QuitToLauncher);
    }
    if text == "disconnect"
        || text == "vid_restart"
        || text == "snd_restart"
        || text == "cfg_save"
        || text.starts_with("cfg_save ")
    {
        return Some(UiCommand::Ignored);
    }
    None
}

/// Where Noolith keeps saved games for `game`: `<settings_dir>/Saves/<game>`
/// when a settings path is known (matching Unreal's `Saved/Noolith/Saves/<Game>`),
/// or `<data_dir>/saves` otherwise.
pub fn saves_dir_for(settings_path: Option<&Path>, data_dir: &Path, game: &str) -> PathBuf {
    let folder_name = if game.is_empty() { "game" } else { game };
    match settings_path.and_then(Path::parent) {
        Some(base) => base.join("Saves").join(folder_name),
        None => data_dir.join("saves"),
    }
}

/// Where Noolith keeps the player's `user.ltx` (key bindings, difficulty and
/// console options) for `game`.
pub fn user_config_path(settings_path: Option<&Path>, data_dir: &Path, game: &str) -> PathBuf {
    let folder_name = if game.is_empty() { "game" } else { game };
    match settings_path.and_then(Path::parent) {
        Some(base) => base.join("User").join(folder_name).join("user.ltx"),
        None => data_dir.join("user.ltx"),
    }
}

/// Formats `unix_secs` (seconds since 1970-01-01 00:00:00 UTC) as
/// `"YYYY-MM-DD HH:MM:SS"` (`SavedGame::real_time`).
pub fn format_utc_timestamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let day_secs = unix_secs % 86_400;
    let hour = day_secs / 3600;
    let minute = (day_secs % 3600) / 60;
    let second = day_secs % 60;

    // Howard Hinnant's civil_from_days (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// Current UTC wall time formatted as `"YYYY-MM-DD HH:MM:SS"`.
pub fn now_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format_utc_timestamp(secs)
}

/// Something in the level that the player can look at and use (`kUSE`): a
/// living person, a corpse, an inventory box, or a scripted usable object.
#[derive(Clone, Copy, Debug)]
pub struct UsableTarget {
    pub id: u16,
    /// Base position in X-Ray metres.
    pub position: [f32; 3],
    /// True for a person or monster (checked at chest 1.1 m and ground 0.2 m);
    /// false for a stash or prop (checked at 0.3 m and 0.0 m).
    pub creature: bool,
}

/// Picks the object `eye` looks most squarely at within `reach` metres
/// (`UNoolithScriptSubsystem::PersonInView`), or `0xFFFF` when there is none.
pub fn usable_in_view(
    eye: [f32; 3],
    direction: [f32; 3],
    reach: f32,
    targets: impl IntoIterator<Item = UsableTarget>,
) -> u16 {
    let dir_len =
        (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2])
            .sqrt();
    if dir_len <= 1e-6 {
        return 0xFFFF;
    }
    let dir = [
        direction[0] / dir_len,
        direction[1] / dir_len,
        direction[2] / dir_len,
    ];
    let max_distance = reach + USE_MARGIN;
    let mut best = 0xFFFF;
    let mut best_dot = USE_MIN_DOT;
    for target in targets {
        let heights: &[f32] = if target.creature {
            &[1.1, 0.2]
        } else {
            &[1.0, 0.4, 0.0]
        };
        for &height in heights {
            let dx = target.position[0] - eye[0];
            let dy = target.position[1] + height - eye[1];
            let dz = target.position[2] - eye[2];
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            if distance > max_distance || distance <= 1e-4 {
                continue;
            }
            let dot = (dx * dir[0] + dy * dir[1] + dz * dir[2]) / distance;
            if dot > best_dot {
                best_dot = dot;
                best = target.id;
            }
        }
    }
    best
}

/// Picks main-menu music tracks in order or at random (`CMMSound::music_Update`
/// / `UNoolithGameUiSubsystem::UpdateMusic`).
#[derive(Clone, Debug)]
pub struct MenuMusic {
    last_track: isize,
    exhausted: bool,
    dice: Dice,
}

impl Default for MenuMusic {
    fn default() -> Self {
        Self::new(0x6D65_6E75)
    }
}

impl MenuMusic {
    pub fn new(seed: u64) -> MenuMusic {
        MenuMusic {
            last_track: -1,
            exhausted: false,
            dice: Dice::new(seed),
        }
    }

    pub fn reset(&mut self) {
        self.last_track = -1;
        self.exhausted = false;
    }

    /// Marks that none of the tracks' sound files existed on disk, so the menu
    /// doesn't retry every frame until reset.
    pub fn mark_missing(&mut self) {
        self.exhausted = true;
    }

    pub fn is_exhausted(&self) -> bool {
        self.exhausted
    }

    /// Chooses the next track name from `tracks`.
    pub fn next_track<'a>(&mut self, tracks: &'a [String], random: bool) -> Option<&'a str> {
        if self.exhausted || tracks.is_empty() {
            return None;
        }
        let index = if random && tracks.len() > 1 {
            ((self.dice.roll() * tracks.len() as f32) as usize).min(tracks.len() - 1)
        } else {
            ((self.last_track + 1).max(0) as usize) % tracks.len()
        };
        self.last_track = index as isize;
        Some(tracks[index].as_str())
    }
}

/// Waits [`DEATH_MENU_DELAY`] seconds after the actor dies before opening the
/// game's main menu once (`NoolithGameUi.cpp`: `DeadFor` / `bDeathMenuShown`).
#[derive(Clone, Copy, Debug, Default)]
pub struct DeathMenuTimer {
    dead_for: f32,
    shown: bool,
}

impl DeathMenuTimer {
    pub fn reset(&mut self) {
        self.dead_for = 0.0;
        self.shown = false;
    }

    /// Advances the timer and returns `true` on the frame the game's main menu
    /// should open.
    pub fn update(&mut self, dead: bool, menu_active: bool, dt: f32) -> bool {
        if !dead {
            self.reset();
            return false;
        }
        self.dead_for += dt.max(0.0);
        if self.dead_for > DEATH_MENU_DELAY && !self.shown && !menu_active {
            self.shown = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::ui::core::color_argb;

    #[test]
    fn new_game_levels_and_console_commands() {
        assert_eq!(new_game_level("soc_original"), "l01_escape");
        assert_eq!(new_game_level("cs_ee"), "marsh");
        assert_eq!(new_game_level("cop_original"), "zaton");
        assert_eq!(new_game_level("anomaly"), "zaton");

        assert_eq!(
            parse_console_command("start server(all/single/alife/new) client(localhost)"),
            Some(UiCommand::NewGame)
        );
        assert_eq!(
            parse_console_command("start server(quicksave/single/alife/load) client(localhost)"),
            Some(UiCommand::LoadGame("quicksave".to_owned()))
        );
        assert_eq!(
            parse_console_command("save  zaton_1 "),
            Some(UiCommand::SaveGame("zaton_1".to_owned()))
        );
        assert_eq!(
            parse_console_command("load zaton_1"),
            Some(UiCommand::LoadGame("zaton_1".to_owned()))
        );
        assert_eq!(
            parse_console_command("load_last_save"),
            Some(UiCommand::LoadLastSave)
        );
        assert_eq!(
            parse_console_command("quit"),
            Some(UiCommand::QuitToLauncher)
        );
        assert_eq!(
            parse_console_command("disconnect"),
            Some(UiCommand::Ignored)
        );
        assert_eq!(parse_console_command("g_game_difficulty gd_stalker"), None);
    }

    #[test]
    fn quad_batches_uv_turns_rotation_and_scissors() {
        let q1 = DrawQuad {
            texture: "ui\\atlas".into(),
            screen: Rect::new(10.0, 20.0, 110.0, 70.0),
            texels: Rect::new(0.0, 0.0, 64.0, 32.0),
            color: color_argb(128, 255, 0, 0),
            ..DrawQuad::default()
        };
        // Same texture and unclipped: merges into the first batch; whole
        // texture mirrored horizontally (`x1 = -1, x2 = 0`) and turned 90 deg.
        let q2 = DrawQuad {
            texture: "ui\\atlas".into(),
            screen: Rect::new(0.0, 0.0, 20.0, 40.0),
            texels: Rect::new(-1.0, 0.0, 0.0, -1.0),
            turn: 1,
            ..DrawQuad::default()
        };
        // Clipped and rotated 90 degrees clockwise around (50, 50): starts a
        // new batch.
        let q3 = DrawQuad {
            texture: "ui\\atlas".into(),
            screen: Rect::new(40.0, 45.0, 60.0, 55.0),
            texels: Rect::new(0.0, 0.0, -1.0, -1.0),
            clipped: true,
            scissor: Rect::new(0.0, 0.0, 512.0, 384.0),
            angle: std::f32::consts::FRAC_PI_2,
            ..DrawQuad::default()
        };
        let missing = DrawQuad {
            texture: "ui\\missing".into(),
            ..DrawQuad::default()
        };

        let (verts, indices, batches) =
            build_quad_batches(&[q1, q2, missing, q3], |name| match name {
                "ui\\atlas" => Some((7, [128.0, 64.0])),
                _ => None,
            });
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].indices, 0..12);
        assert_eq!(batches[0].scissor, None);
        assert_eq!(batches[1].indices, 12..18);
        assert_eq!(batches[1].scissor, Some(Rect::new(0.0, 0.0, 512.0, 384.0)));
        assert_eq!(verts.len(), 12);
        assert_eq!(indices.len(), 18);

        // First quad: 64/128 = 0.5, 32/64 = 0.5, red = 1.0, alpha = 128/255.
        assert_eq!(verts[0].uv, [0.0, 0.0]);
        assert_eq!(verts[2].uv, [0.5, 0.5]);
        assert!((verts[0].color[0] - 1.0).abs() < 1e-5);
        assert!((verts[0].color[3] - 128.0 / 255.0).abs() < 1e-5);

        // Second quad: mirrored x (u1=1, u2=0) and turned 1 quarter clockwise,
        // so corner 0 takes base corner 3 ([u1, v2] = [1.0, 1.0]).
        assert_eq!(verts[4].uv, [1.0, 1.0]);

        // Third quad: top-left (40, 45) rotated +90 deg around (50, 50) ->
        // dx=-10, dy=-5 -> (50 + 5, 50 - 10) = (55, 40).
        assert!((verts[8].position[0] - 55.0).abs() < 1e-4);
        assert!((verts[8].position[1] - 40.0).abs() < 1e-4);

        assert_eq!(
            scissor_pixels(
                Rect::new(256.0, 192.0, 768.0, 576.0),
                [0, 0, 1920, 1080],
                [1920, 1080]
            ),
            Some([480, 270, 960, 540])
        );
        assert_eq!(
            scissor_pixels(
                Rect::new(500.0, 500.0, 500.0, 600.0),
                [0, 0, 1920, 1080],
                [1920, 1080]
            ),
            None
        );
    }

    #[test]
    fn usable_targets_music_and_death_timer() {
        let targets = [
            UsableTarget {
                id: 10,
                position: [0.0, 0.0, 1.8],
                creature: true,
            },
            UsableTarget {
                id: 11,
                position: [3.0, 0.0, 1.8],
                creature: true,
            },
            UsableTarget {
                id: 12,
                position: [0.0, 0.0, 1.5],
                creature: false,
            },
        ];
        // Eye at 1.6 m looking straight along +Z: person 10's chest at 1.1 m
        // is closer to the sight line than box 12 at 0.3 m.
        assert_eq!(
            usable_in_view([0.0, 1.6, 0.0], [0.0, 0.0, 1.0], USE_REACH, targets),
            10
        );
        // Looking down towards the stash box at (0, 0.3, 1.5).
        assert_eq!(
            usable_in_view([0.0, 1.6, 0.0], [0.0, -0.7, 1.0], USE_REACH, [targets[2]]),
            12
        );

        let tracks = vec!["music\\menu_1".to_owned(), "music\\menu_2".to_owned()];
        let mut music = MenuMusic::new(1);
        assert_eq!(music.next_track(&tracks, false), Some("music\\menu_1"));
        assert_eq!(music.next_track(&tracks, false), Some("music\\menu_2"));
        assert_eq!(music.next_track(&tracks, false), Some("music\\menu_1"));
        music.mark_missing();
        assert_eq!(music.next_track(&tracks, false), None);

        let mut death = DeathMenuTimer::default();
        assert!(!death.update(true, false, 3.5));
        assert!(death.update(true, false, 0.6));
        assert!(!death.update(true, false, 1.0));
        assert!(!death.update(false, false, 0.1));
        assert!(death.update(true, false, 4.5));

        assert_eq!(format_utc_timestamp(0), "1970-01-01 00:00:00");
        assert_eq!(format_utc_timestamp(1_794_119_701), "2026-11-08 06:35:01");
    }
}
