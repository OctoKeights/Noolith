//! The games' text as Rust strings.
//!
//! The games' files are not UTF-8: configs and scripts are single-byte text
//! (ASCII, with Windows-1251 or another code page in comments and a few
//! values). The C++ kept them as bytes in `std::string`. Here a game string is
//! a `String` whose every char is one of the file's bytes (U+0000..U+00FF), so
//! no byte is lost or changed, ASCII reads as itself, and comparing two strings
//! orders them as comparing their bytes did. What the player reads is converted
//! from its code page where it is shown, not here.

/// Returns a game file's bytes as a game string: each byte becomes the char of
/// the same value.
pub fn from_game_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// Returns the bytes of a game string, as the file had them. A char past U+00FF
/// (not from a game file) becomes '?'.
pub fn to_game_bytes(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
        .collect()
}

/// C's `isspace` in the "C" locale, which X-Ray's parsing uses: space, tab,
/// line feed, vertical tab, form feed and carriage return. Rust's
/// `is_ascii_whitespace` leaves out the vertical tab.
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

/// The Unicode code points for Windows-1251 bytes 0x80-0xBF (0xC0-0xFF map to
/// U+0410-U+044F).
const CP1251_HIGH: [u16; 64] = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039,
    0x040A, 0x040C, 0x040B, 0x040F, 0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F, 0x00A0, 0x040E, 0x045E, 0x0408,
    0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB,
    0x0458, 0x0405, 0x0455, 0x0457,
];

/// Converts Windows-1251 (the original games' encoding) to Unicode. The port of
/// `Cp1251ToUtf8` in `Converter/NoolithData/src/Text.cpp`, as are the functions
/// below it.
pub fn cp1251_to_utf8(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &c in bytes {
        let code = match c {
            0..=0x7F => u32::from(c),
            0xC0..=0xFF => 0x0410 + u32::from(c - 0xC0),
            _ => u32::from(CP1251_HIGH[usize::from(c - 0x80)]),
        };
        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
    }
    out
}

/// C's `strtoul(text, nullptr, 10)` as the games' platform has it (a 32-bit
/// `unsigned long`): white space, a sign, and the digits there are (none for
/// 0). A number with a minus wraps round, and one too large is the largest
/// there is.
pub fn strtoul(text: &str) -> u32 {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() && is_space(bytes[pos] as char) {
        pos += 1;
    }
    let negative = bytes.get(pos) == Some(&b'-');
    if matches!(bytes.get(pos), Some(b'-' | b'+')) {
        pos += 1;
    }
    let mut value = 0u32;
    let mut overflow = false;
    while let Some(digit) = bytes.get(pos).filter(|c| c.is_ascii_digit()) {
        match value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u32::from(digit - b'0')))
        {
            Some(v) => value = v,
            None => overflow = true,
        }
        pos += 1;
    }
    if overflow {
        u32::MAX
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// Converts UTF-8 to Windows-1251 (the games' fonts index their glyphs by that
/// code page). A character the code page lacks becomes '?'.
///
/// It takes bytes because the C++ did, and reads them as loosely: a broken
/// sequence, or a character past the three-byte range, is one unknown character
/// (which comes out as 0x98, the byte the code page leaves empty).
pub fn utf8_to_cp1251(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let at = |k: usize| u32::from(text[i + k]);
        let (code, length) = if c < 0x80 {
            (u32::from(c), 1)
        } else if (c >> 5) == 0x6 && i + 1 < text.len() {
            (((u32::from(c) & 0x1F) << 6) | (at(1) & 0x3F), 2)
        } else if (c >> 4) == 0xE && i + 2 < text.len() {
            (
                ((u32::from(c) & 0x0F) << 12) | ((at(1) & 0x3F) << 6) | (at(2) & 0x3F),
                3,
            )
        } else if (c >> 3) == 0x1E && i + 3 < text.len() {
            (0xFFFD, 4)
        } else {
            (0xFFFD, 1)
        };
        i += length;
        if code < 0x80 {
            out.push(code as u8);
        } else if (0x0410..=0x044F).contains(&code) {
            out.push((0xC0 + (code - 0x0410)) as u8);
        } else {
            let found = CP1251_HIGH.iter().position(|&high| u32::from(high) == code);
            out.push(found.map(|k| 0x80 + k as u8).unwrap_or(b'?'));
        }
    }
    out
}

/// Returns true if the bytes are shaped like UTF-8 (Enhanced Edition files are
/// UTF-8). It is the C++'s test: lead bytes and continuation bytes in the right
/// places, nothing more.
pub fn is_valid_utf8(text: &[u8]) -> bool {
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let more = if c < 0x80 {
            0
        } else if (c >> 5) == 0x6 {
            1
        } else if (c >> 4) == 0xE {
            2
        } else if (c >> 3) == 0x1E {
            3
        } else {
            return false;
        };
        if more > 0 && i + more >= text.len() {
            return false;
        }
        if (1..=more).any(|k| (text[i + k] >> 6) != 0x2) {
            return false;
        }
        i += more + 1;
    }
    true
}

/// Returns a game file's text as Unicode: taken as UTF-8 if it is shaped like
/// it (with a byte order mark removed), and otherwise decoded from
/// Windows-1251. Bytes shaped like UTF-8 that still aren't it, which the C++
/// passed on as they were, have the wrong part replaced.
pub fn to_utf8(text: &[u8]) -> String {
    if text.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&text[3..]).into_owned();
    }
    if is_valid_utf8(text) {
        String::from_utf8_lossy(text).into_owned()
    } else {
        cp1251_to_utf8(text)
    }
}

/// C's `strtod` in the "C" locale: returns the number at the start of the text
/// (after white space) and how many bytes of the text it took, or `(0.0, 0)` if
/// there is no number. This is what X-Ray's `atof` and the converter's readers
/// parse numbers with, so "1.5f", "12abc" and "0x10" give what they gave there.
pub fn strtod(text: &str) -> (f64, usize) {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() && is_space(bytes[pos] as char) {
        pos += 1;
    }
    let mut negative = false;
    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
        negative = bytes[pos] == b'-';
        pos += 1;
    }
    let signed = |value: f64| if negative { -value } else { value };
    let word = |from: usize, word: &[u8]| {
        bytes.len() >= from + word.len()
            && bytes[from..from + word.len()].eq_ignore_ascii_case(word)
    };
    if word(pos, b"infinity") {
        return (signed(f64::INFINITY), pos + 8);
    }
    if word(pos, b"inf") {
        return (signed(f64::INFINITY), pos + 3);
    }
    if word(pos, b"nan") {
        let mut end = pos + 3;
        // nan(characters).
        if bytes.get(end) == Some(&b'(') {
            let mut close = end + 1;
            while close < bytes.len()
                && (bytes[close].is_ascii_alphanumeric() || bytes[close] == b'_')
            {
                close += 1;
            }
            if bytes.get(close) == Some(&b')') {
                end = close + 1;
            }
        }
        return (signed(f64::NAN), end);
    }
    let digit_at = |at: usize, hex: bool| {
        bytes.get(at).is_some_and(|c| {
            if hex {
                c.is_ascii_hexdigit()
            } else {
                c.is_ascii_digit()
            }
        })
    };

    // A hexadecimal number: 0x1F, 0x1.8p3.
    if bytes.get(pos) == Some(&b'0')
        && matches!(bytes.get(pos + 1), Some(b'x' | b'X'))
        && (digit_at(pos + 2, true)
            || (bytes.get(pos + 2) == Some(&b'.') && digit_at(pos + 3, true)))
    {
        let mut at = pos + 2;
        let mut value = 0.0f64;
        let mut exponent = 0i32;
        let mut seen_point = false;
        loop {
            match bytes.get(at) {
                Some(c) if c.is_ascii_hexdigit() => {
                    value = value * 16.0 + f64::from((*c as char).to_digit(16).unwrap_or(0));
                    if seen_point {
                        exponent -= 4;
                    }
                }
                Some(b'.') if !seen_point => seen_point = true,
                _ => break,
            }
            at += 1;
        }
        if matches!(bytes.get(at), Some(b'p' | b'P')) {
            let mut digits = at + 1;
            let minus = bytes.get(digits) == Some(&b'-');
            if matches!(bytes.get(digits), Some(b'+' | b'-')) {
                digits += 1;
            }
            if digit_at(digits, false) {
                let mut power = 0i32;
                while digit_at(digits, false) {
                    power = power
                        .saturating_mul(10)
                        .saturating_add(i32::from(bytes[digits] - b'0'));
                    digits += 1;
                }
                exponent = exponent.saturating_add(if minus { -power } else { power });
                at = digits;
            }
        }
        return (
            signed(value * 2f64.powi(exponent.clamp(-100_000, 100_000))),
            at,
        );
    }

    let start = pos;
    while digit_at(pos, false) {
        pos += 1;
    }
    let mut digits = pos - start;
    if bytes.get(pos) == Some(&b'.') {
        let fraction = pos + 1;
        let mut end = fraction;
        while digit_at(end, false) {
            end += 1;
        }
        digits += end - fraction;
        if digits > 0 {
            pos = end;
        }
    }
    if digits == 0 {
        return (0.0, 0);
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        let mut end = pos + 1;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        if digit_at(end, false) {
            while digit_at(end, false) {
                end += 1;
            }
            pos = end;
        }
    }
    (signed(text[start..pos].parse::<f64>().unwrap_or(0.0)), pos)
}

/// C's `atof`.
pub fn atof(text: &str) -> f64 {
    strtod(text).0
}

/// C's `strtof`: as [`strtod`], rounded once to a float (not through a double).
pub fn strtof(text: &str) -> (f32, usize) {
    let (value, length) = strtod(text);
    if length == 0 {
        return (0.0, 0);
    }
    let number = text[..length].trim_start_matches(is_space);
    let (negative, digits) = match number.as_bytes().first() {
        Some(b'-') => (true, &number[1..]),
        Some(b'+') => (false, &number[1..]),
        _ => (false, number),
    };
    let decimal = digits
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'));
    match digits.parse::<f32>() {
        Ok(parsed) if decimal => (if negative { -parsed } else { parsed }, length),
        _ => (value as f32, length),
    }
}

/// C's `strtol(text, &end, 10)` as the games' platform has it (a 32-bit
/// `long`): returns the whole number at the start of the text (after white
/// space) and how many bytes it took, or `(0, 0)` if there is none. A number
/// too large is the largest there is.
pub fn strtol(text: &str) -> (i32, usize) {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() && is_space(bytes[pos] as char) {
        pos += 1;
    }
    let mut negative = false;
    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
        negative = bytes[pos] == b'-';
        pos += 1;
    }
    let start = pos;
    let mut value = 0i64;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[pos] - b'0'));
        pos += 1;
    }
    if pos == start {
        return (0, 0);
    }
    let value = if negative { -value } else { value };
    (
        value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        pos,
    )
}

/// `std::clamp` for floats as GCC's library makes it (`std::min(std::max(value,
/// low), high)`): the value itself when it is not a number, and for a range the
/// wrong way round (which C++ leaves open), the upper end.
pub fn clamp_f32(value: f32, low: f32, high: f32) -> f32 {
    let raised = if value < low { low } else { value };
    if high < raised {
        high
    } else {
        raised
    }
}

/// C's `printf("%.<precision>g")`: the shortest of fixed and exponent form at
/// that many significant digits, with trailing zeros removed. `format_g(v, 6)`
/// is plain `%g`, and `format_g(v, 17)` is what a C++ stream at `precision(17)`
/// writes.
pub fn format_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let precision = precision.max(1);
    let exponent_form = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = exponent_form
        .split_once('e')
        .unwrap_or((&exponent_form, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let strip = |digits: &str| {
        if digits.contains('.') {
            digits
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        } else {
            digits.to_string()
        }
    };
    if exponent < -4 || exponent >= precision as i32 {
        format!(
            "{}e{}{:02}",
            strip(mantissa),
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        )
    } else {
        strip(&format!(
            "{:.*}",
            (precision as i32 - 1 - exponent) as usize,
            value
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_pages() {
        // Windows-1251 to UTF-8 (Pripyat in Cyrillic), and back.
        let pripyat = b"\xCF\xF0\xE8\xEF\xFF\xF2\xFC";
        assert_eq!(
            cp1251_to_utf8(pripyat),
            "\u{41F}\u{440}\u{438}\u{43F}\u{44F}\u{442}\u{44C}"
        );
        assert_eq!(utf8_to_cp1251(cp1251_to_utf8(pripyat).as_bytes()), pripyat);
        assert_eq!(to_utf8(b"plain ascii"), "plain ascii"); // ASCII stays as is
        assert_eq!(to_utf8(pripyat), cp1251_to_utf8(pripyat));
        assert_eq!(to_utf8(b"\xEF\xBB\xBFbom"), "bom");
        assert_eq!(to_utf8("\u{44F}\u{2116}".as_bytes()), "\u{44F}\u{2116}");
        // Every byte of the code page but the one it leaves empty survives the round
        // trip.
        let all: Vec<u8> = (0..=255u8).filter(|&c| c != 0x98).collect();
        assert_eq!(utf8_to_cp1251(cp1251_to_utf8(&all).as_bytes()), all);
        // A character the code page lacks is '?'. One outside the three-byte range, or
        // a broken one, comes out as the code page's one empty byte (0x98), as it did
        // in the C++.
        assert_eq!(
            utf8_to_cp1251("a\u{4E2D}\u{1F600}\u{E9}".as_bytes()),
            b"a?\x98?"
        );
        assert_eq!(utf8_to_cp1251(b"x\xC3"), b"x\x98"); // cut short
        assert!(
            is_valid_utf8(b"")
                && is_valid_utf8("\u{44F}".as_bytes())
                && !is_valid_utf8(b"\xD1")
                && !is_valid_utf8(b"\xFF")
                && !is_valid_utf8(b"\x80")
        );
    }

    #[test]
    fn c_numbers() {
        assert_eq!(strtod("1.5f"), (1.5, 3));
        assert_eq!(strtod("  -12abc"), (-12.0, 5));
        assert_eq!(strtod("+.5e2x"), (50.0, 5));
        assert_eq!(strtod("7."), (7.0, 2));
        assert_eq!(strtod("1e"), (1.0, 1));
        assert_eq!(strtod("1e+"), (1.0, 1));
        assert_eq!(strtod("2E-1"), (0.2, 4));
        assert_eq!(strtod("."), (0.0, 0));
        assert_eq!(strtod("abc"), (0.0, 0));
        assert_eq!(strtod("-"), (0.0, 0));
        assert_eq!(strtod(""), (0.0, 0));
        assert_eq!(strtod("0x10"), (16.0, 4));
        assert_eq!(strtod("0x1.8p1"), (3.0, 7));
        assert_eq!(strtod("0x"), (0.0, 1));
        assert_eq!(strtod("-inf"), (f64::NEG_INFINITY, 4));
        assert_eq!(strtod("Infinity!"), (f64::INFINITY, 8));
        assert!(strtod("nan(1)").0.is_nan() && strtod("nan(1)").1 == 6);
        assert_eq!(strtod("1e999"), (f64::INFINITY, 5));
        assert_eq!(strtod("0.1"), (0.1, 3));
        assert_eq!(atof("\t3.25, 4"), 3.25);
        assert_eq!(strtof("0.1x"), (0.1f32, 3));
        assert_eq!(strtof(" -2.5e1"), (-25.0, 7));
        assert_eq!(strtof("0x10"), (16.0, 4));
        assert_eq!(strtof("x"), (0.0, 0));
        assert_eq!(strtol("  -42abc"), (-42, 5));
        assert_eq!(strtol("+7"), (7, 2));
        assert_eq!(strtol("abc"), (0, 0));
        assert_eq!(strtol("-"), (0, 0));
        assert_eq!(strtol("99999999999999999999"), (i32::MAX, 20));
        assert_eq!(strtol("-99999999999"), (i32::MIN, 12));
        assert!(
            clamp_f32(5.0, 0.0, 1.0) == 1.0
                && clamp_f32(-5.0, 0.0, 1.0) == 0.0
                && clamp_f32(f32::NAN, 0.0, 1.0).is_nan()
        );
        assert!(
            clamp_f32(-5.0, 1.0, 0.0) == 0.0
                && clamp_f32(0.5, 1.0, 0.0) == 0.0
                && clamp_f32(5.0, 1.0, 0.0) == 0.0
        );
    }

    #[test]
    fn c_number_text() {
        let g = |value: f64| format_g(value, 6);
        assert_eq!(g(0.0), "0");
        assert_eq!(g(-0.0), "-0");
        assert_eq!(g(1.0), "1");
        assert_eq!(g(0.5), "0.5");
        assert_eq!(g(f64::from(0.12f32)), "0.12");
        assert_eq!(g(f64::from(1.2f32)), "1.2");
        assert_eq!(g(100000.0), "100000");
        assert_eq!(g(1000000.0), "1e+06");
        assert_eq!(g(1234567.0), "1.23457e+06");
        assert_eq!(g(0.0001), "0.0001");
        assert_eq!(g(0.00001), "1e-05");
        assert_eq!(g(-123.456789), "-123.457");
        assert_eq!(g(999999.5), "1e+06"); // rounds up into the exponent form
        assert_eq!(g(1e100), "1e+100");
        assert_eq!(g(f64::INFINITY), "inf");
        assert_eq!(format_g(0.1, 17), "0.10000000000000001");
        assert_eq!(format_g(-300.25, 17), "-300.25");
        assert_eq!(format_g(77400.0, 17), "77400");
        assert_eq!(format_g(1e22, 17), "1e+22");
        assert_eq!(format_g(1.0 / 3.0, 17), "0.33333333333333331");
    }

    #[test]
    fn bytes_round_trip_and_keep_their_order() {
        let bytes: Vec<u8> = (0..=255).collect();
        let text = from_game_bytes(&bytes);
        assert_eq!(to_game_bytes(&text), bytes);
        // Byte order is string order, which the sorted config lines rely on.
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
