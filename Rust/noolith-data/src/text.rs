//! The games' text as Rust strings.
//!
//! The games' files are not UTF-8: configs and scripts are single-byte text (ASCII with
//! Windows-1251 or another code page in comments and a few values). The C++ kept them as bytes
//! in `std::string`. Here a game string is a `String` whose every char is one of the file's
//! bytes (U+0000..U+00FF), so no byte is lost or changed, ASCII reads as itself, and comparing
//! two strings orders them as comparing their bytes did. What the player reads is converted
//! from its code page where it is shown, not here.

/// A game file's bytes as a game string: each byte becomes the char of the same value.
pub fn from_game_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// The bytes of a game string, as the file had them. A char past U+00FF (not from a game file)
/// becomes '?'.
pub fn to_game_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
}

/// C's `isspace` in the "C" locale, which X-Ray's parsing uses: space, tab, line feed,
/// vertical tab, form feed, carriage return. (Rust's `is_ascii_whitespace` leaves out the
/// vertical tab.)
pub fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Trims C whitespace from both ends.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// C's `tolower` over the string: ASCII letters only.
pub fn lower(text: &str) -> String {
    text.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip_and_keep_their_order() {
        let bytes: Vec<u8> = (0..=255).collect();
        let text = from_game_bytes(&bytes);
        assert_eq!(to_game_bytes(&text), bytes);
        // Byte order is string order (what the sorted config lines rely on).
        assert!(from_game_bytes(&[0x7F]) < from_game_bytes(&[0x80]));
        assert!(from_game_bytes(&[0xC0]) < from_game_bytes(&[0xFF]));
    }

    #[test]
    fn c_whitespace() {
        assert_eq!(trim(" \t\x0B value \r\n"), "value");
        assert_eq!(trim("\u{A0}x"), "\u{A0}x"); // a code page's byte 0xA0 is not a space to C
        assert_eq!(lower("AbC\u{C0}"), "abc\u{C0}");
    }
}
