//! Texture names as the converted data keys them (from
//! `Converter/NoolithData/src/TextureConversion.cpp`; the conversion itself is not ported yet).

use crate::paths::normalize_game_path;

/// The path without its file extension.
pub fn strip_extension(path: &str) -> &str {
    let dot = path.rfind('.');
    let slash = path.rfind(['\\', '/']);
    match (dot, slash) {
        (None, _) => path,
        (Some(dot), Some(slash)) if dot < slash => path,
        (Some(dot), _) => &path[..dot],
    }
}

/// "textures\wood\wood_board1.dds" -> "textures/wood/wood_board1"
pub fn texture_key(game_path: &str) -> String {
    strip_extension(&normalize_game_path(game_path)).replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(texture_key("Textures\\Wood\\wood_board1.DDS"), "textures/wood/wood_board1");
        assert_eq!(texture_key("levels/zaton/lmap#1_1"), "levels/zaton/lmap#1_1");
        assert_eq!(strip_extension("a.b\\c"), "a.b\\c");
        assert_eq!(strip_extension("a.b\\c.d.e"), "a.b\\c.d");
    }
}
