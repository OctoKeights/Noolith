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

/// The characters of Windows-1251 bytes 0x80-0xBF (0xC0-0xFF are
/// U+0410-U+044F). Byte 0x98, which the code page leaves empty, is U+FFFD.
const CP1251_HIGH: [char; 64] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{FFFD}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
];

/// Returns the character of a Windows-1251 byte.
fn cp1251_char(byte: u8) -> char {
    match byte {
        0x00..=0x7F => char::from(byte),
        0x80..=0xBF => CP1251_HIGH[usize::from(byte - 0x80)],
        0xC0..=0xFF => {
            char::from_u32(0x0410 + u32::from(byte - 0xC0)).expect("U+0410..U+044F are characters")
        }
    }
}

/// Returns the Windows-1251 byte of a code point, or '?' if the code page lacks
/// it.
fn cp1251_byte(code: u32) -> u8 {
    match code {
        0x00..=0x7F => u8::try_from(code).ok(),
        0x0410..=0x044F => u8::try_from(code - 0x0410).ok().map(|offset| 0xC0 + offset),
        _ => (0x80..=0xBF)
            .zip(CP1251_HIGH)
            .find_map(|(byte, high)| (u32::from(high) == code).then_some(byte)),
    }
    .unwrap_or(b'?')
}

/// Converts Windows-1251 (the original games' encoding) to Unicode. The port of
/// `Cp1251ToUtf8` in `Converter/NoolithData/src/Text.cpp`, as are the functions
/// below it.
pub fn cp1251_to_utf8(bytes: &[u8]) -> String {
    bytes.iter().copied().map(cp1251_char).collect()
}

/// How many continuation bytes follow a UTF-8 lead byte, or `None` if the byte
/// can't start a character.
fn continuation_count(lead: u8) -> Option<usize> {
    match lead {
        0x00..=0x7F => Some(0),
        0xC0..=0xDF => Some(1),
        0xE0..=0xEF => Some(2),
        0xF0..=0xF7 => Some(3),
        _ => None,
    }
}

/// Converts UTF-8 to Windows-1251 (the games' fonts index their glyphs by that
/// code page). A character the code page lacks becomes '?'.
///
/// It takes bytes because the C++ did, and reads them as loosely: a broken
/// sequence, or a character past the three-byte range, is one unknown character
/// (which comes out as 0x98, the byte the code page leaves empty).
pub fn utf8_to_cp1251(text: &[u8]) -> Vec<u8> {
    const UNKNOWN: u32 = 0xFFFD;
    let low_bits = |byte: &u8, mask: u8| u32::from(byte & mask);
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [lead, tail @ ..] = rest {
        let (code, used) = match (continuation_count(*lead), tail) {
            (Some(0), _) => (u32::from(*lead), 0),
            (Some(1), [second, ..]) => ((low_bits(lead, 0x1F) << 6) | low_bits(second, 0x3F), 1),
            (Some(2), [second, third, ..]) => (
                (low_bits(lead, 0x0F) << 12)
                    | (low_bits(second, 0x3F) << 6)
                    | low_bits(third, 0x3F),
                2,
            ),
            (Some(3), [_, _, _, ..]) => (UNKNOWN, 3),
            _ => (UNKNOWN, 0),
        };
        out.push(cp1251_byte(code));
        rest = &tail[used..];
    }
    out
}

/// Returns true if the bytes are shaped like UTF-8 (Enhanced Edition files are
/// UTF-8). It is the C++'s test: lead bytes and continuation bytes in the right
/// places, nothing more.
pub fn is_valid_utf8(text: &[u8]) -> bool {
    let mut rest = text;
    while let [lead, tail @ ..] = rest {
        let Some((continuation, after)) =
            continuation_count(*lead).and_then(|count| tail.split_at_checked(count))
        else {
            return false;
        };
        if !continuation.iter().all(|byte| byte >> 6 == 0b10) {
            return false;
        }
        rest = after;
    }
    true
}

/// Returns a game file's text as Unicode: taken as UTF-8 if it is shaped like
/// it (with a byte order mark removed), and otherwise decoded from
/// Windows-1251. Bytes shaped like UTF-8 that still aren't it, which the C++
/// passed on as they were, have the wrong part replaced.
pub fn to_utf8(text: &[u8]) -> String {
    if let Some(body) = text.strip_prefix(b"\xEF\xBB\xBF") {
        String::from_utf8_lossy(body).into_owned()
    } else if is_valid_utf8(text) {
        String::from_utf8_lossy(text).into_owned()
    } else {
        cp1251_to_utf8(text)
    }
}

/// Returns a game string (bytes as chars) as Unicode text (`ToUtf8`).
pub fn game_to_utf8(text: &str) -> String {
    to_utf8(&to_game_bytes(text))
}

/// Reads a number's text the way C's conversions do: a byte at a time, from
/// after the white space it starts with. Lookahead is a copy of the scanner
/// that is kept if what it read was part of the number.
#[derive(Clone, Copy)]
struct Scanner<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Scanner<'a> {
    /// Starts after the text's leading white space.
    fn new(text: &'a str) -> Scanner<'a> {
        let bytes = text.as_bytes();
        let position = bytes
            .iter()
            .position(|&byte| !is_space(char::from(byte)))
            .unwrap_or(bytes.len());
        Scanner { bytes, position }
    }

    fn rest(&self) -> &'a [u8] {
        &self.bytes[self.position..]
    }

    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    /// Takes the next byte if it is `byte`, in either case.
    fn take(&mut self, byte: u8) -> bool {
        let found = self
            .peek()
            .is_some_and(|next| next.eq_ignore_ascii_case(&byte));
        if found {
            self.position += 1;
        }
        found
    }

    /// Takes `word` if the text goes on with it, in either case.
    fn take_word(&mut self, word: &[u8]) -> bool {
        let found = self
            .rest()
            .get(..word.len())
            .is_some_and(|next| next.eq_ignore_ascii_case(word));
        if found {
            self.position += word.len();
        }
        found
    }

    /// Takes the bytes for which `wanted` holds, and returns them.
    fn take_while(&mut self, wanted: impl Fn(u8) -> bool) -> &'a [u8] {
        let rest = self.rest();
        let length = rest
            .iter()
            .position(|&byte| !wanted(byte))
            .unwrap_or(rest.len());
        self.position += length;
        &rest[..length]
    }

    fn take_digits(&mut self) -> &'a [u8] {
        self.take_while(|byte| byte.is_ascii_digit())
    }

    /// Takes a '+' or a '-', and returns whether it was a minus.
    fn take_sign(&mut self) -> bool {
        if self.take(b'-') {
            true
        } else {
            self.take(b'+');
            false
        }
    }

    /// Takes "inf", "infinity", "nan" or "nan(characters)".
    fn take_special(&mut self) -> Option<f64> {
        if self.take_word(b"infinity") || self.take_word(b"inf") {
            return Some(f64::INFINITY);
        }
        if !self.take_word(b"nan") {
            return None;
        }
        let mut characters = *self;
        if characters.take(b'(') {
            characters.take_while(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            if characters.take(b')') {
                *self = characters;
            }
        }
        Some(f64::NAN)
    }

    /// Takes an exponent (`marker`, a sign and at least one digit), and returns
    /// its value, held at the ends of an `i32`.
    fn take_exponent(&mut self, marker: u8) -> Option<i32> {
        let mut exponent = *self;
        if !exponent.take(marker) {
            return None;
        }
        let negative = exponent.take_sign();
        let digits = exponent.take_digits();
        if digits.is_empty() {
            return None;
        }
        *self = exponent;
        let power = digits.iter().fold(0i32, |power, digit| {
            power
                .saturating_mul(10)
                .saturating_add(i32::from(digit - b'0'))
        });
        Some(if negative { -power } else { power })
    }

    /// Takes a hexadecimal number (0x1F, 0x1.8p3) and returns its value.
    fn take_hexadecimal(&mut self) -> Option<f64> {
        let starts = match self.rest() {
            [b'0', b'x' | b'X', b'.', next, ..] | [b'0', b'x' | b'X', next, ..] => {
                next.is_ascii_hexdigit()
            }
            _ => false,
        };
        if !starts {
            return None;
        }
        self.position += 2;
        let mut value = 0.0f64;
        let mut exponent = 0i32;
        let mut seen_point = false;
        while let Some(next) = self.peek() {
            if let Some(digit) = char::from(next).to_digit(16) {
                value = value * 16.0 + f64::from(digit);
                if seen_point {
                    exponent -= 4;
                }
            } else if next == b'.' && !seen_point {
                seen_point = true;
            } else {
                break;
            }
            self.position += 1;
        }
        if let Some(power) = self.take_exponent(b'p') {
            exponent = exponent.saturating_add(power);
        }
        Some(value * 2f64.powi(exponent.clamp(-100_000, 100_000)))
    }

    /// Takes a decimal number (digits, a point and digits, at least one digit in
    /// all, and an exponent), and returns whether there was one.
    fn take_decimal(&mut self) -> bool {
        let whole = self.take_digits().len();
        let mut fraction = *self;
        let has_point = fraction.take(b'.');
        let fraction_digits = fraction.take_digits().len();
        if whole + fraction_digits == 0 {
            return false;
        }
        if has_point {
            *self = fraction;
        }
        self.take_exponent(b'e');
        true
    }
}

/// C's `strtoul(text, nullptr, 10)` as the games' platform has it (a 32-bit
/// `unsigned long`): white space, a sign, and the digits there are (none for
/// 0). A number with a minus wraps round, and one too large is the largest
/// there is.
pub fn strtoul(text: &str) -> u32 {
    let mut scanner = Scanner::new(text);
    let negative = scanner.take_sign();
    let value = scanner.take_digits().iter().try_fold(0u32, |value, digit| {
        value.checked_mul(10)?.checked_add(u32::from(digit - b'0'))
    });
    match value {
        None => u32::MAX,
        Some(value) if negative => value.wrapping_neg(),
        Some(value) => value,
    }
}

/// C's `strtod` in the "C" locale: returns the number at the start of the text
/// (after white space) and how many bytes of the text it took, or `(0.0, 0)` if
/// there is no number. This is what X-Ray's `atof` and the converter's readers
/// parse numbers with, so "1.5f", "12abc" and "0x10" give what they gave there.
pub fn strtod(text: &str) -> (f64, usize) {
    let mut scanner = Scanner::new(text);
    let negative = scanner.take_sign();
    let signed = |value: f64| if negative { -value } else { value };
    if let Some(value) = scanner
        .take_special()
        .or_else(|| scanner.take_hexadecimal())
    {
        return (signed(value), scanner.position);
    }
    let start = scanner.position;
    if !scanner.take_decimal() {
        return (0.0, 0);
    }
    let value = text[start..scanner.position].parse().unwrap_or(0.0);
    (signed(value), scanner.position)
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
    let (negative, digits) = match number.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, number.strip_prefix('+').unwrap_or(number)),
    };
    let decimal = digits
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-'));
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
    let mut scanner = Scanner::new(text);
    let negative = scanner.take_sign();
    let digits = scanner.take_digits();
    if digits.is_empty() {
        return (0, 0);
    }
    let magnitude = digits.iter().fold(0i64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    let value = if negative { -magnitude } else { magnitude };
    let held = i32::try_from(value).unwrap_or(if negative { i32::MIN } else { i32::MAX });
    (held, scanner.position)
}

/// Removes the zeros at the end of a number's fraction, and the point if
/// nothing is left after it.
fn strip_fraction_zeros(digits: &str) -> &str {
    if digits.contains('.') {
        digits.trim_end_matches('0').trim_end_matches('.')
    } else {
        digits
    }
}

/// C's `printf("%.<precision>g")`: the shortest of fixed and exponent form at
/// that many significant digits, with trailing zeros removed. `format_g(v, 6)`
/// is plain `%g`, and `format_g(v, 17)` is what a C++ stream at `precision(17)`
/// writes.
pub fn format_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        let sign = if value.is_sign_negative() { "-" } else { "" };
        return format!("{sign}nan");
    }
    if value.is_infinite() {
        let sign = if value < 0.0 { "-" } else { "" };
        return format!("{sign}inf");
    }
    let precision = precision.max(1);
    let exponent_form = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = exponent_form
        .split_once('e')
        .unwrap_or((&exponent_form, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits = i32::try_from(precision).unwrap_or(i32::MAX);
    if exponent < -4 || exponent >= digits {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{}e{sign}{:02}",
            strip_fraction_zeros(mantissa),
            exponent.unsigned_abs()
        )
    } else {
        let decimals = usize::try_from(digits - 1 - exponent).unwrap_or(0);
        strip_fraction_zeros(&format!("{value:.decimals$}")).to_string()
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
