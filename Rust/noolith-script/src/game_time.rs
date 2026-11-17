//! X-Ray's game time (OpenXRay xrGame/date_time.cpp; `ScriptExportsGame.cpp`'s
//! `GenerateTime` and `SplitTime`): milliseconds since 1 January of year 1.

fn leap(years: u32) -> u64 {
    u64::from(years.is_multiple_of(400) || (years.is_multiple_of(4) && !years.is_multiple_of(100)))
}

/// date_time.cpp's `generate_time`. The arithmetic is the C++'s, in unsigned 64
/// bits.
pub fn generate_time(
    years: u32,
    months: u32,
    days: u32,
    hours: u32,
    minutes: u32,
    seconds: u32,
    ms: u32,
) -> u64 {
    let extra = leap(years);
    let y1 = u64::from(years).wrapping_sub(1);
    let mut r = y1
        .wrapping_mul(365)
        .wrapping_add(y1 / 4)
        .wrapping_sub(y1 / 100)
        .wrapping_add(y1 / 400);
    const MONTH_DAYS: [u64; 11] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30];
    let mut m = 1u32;
    while m < months && m <= 11 {
        r = r.wrapping_add(MONTH_DAYS[(m - 1) as usize] + if m == 2 { extra } else { 0 });
        m += 1;
    }
    r = r.wrapping_add(u64::from(days).wrapping_sub(1));
    r = r.wrapping_mul(24).wrapping_add(u64::from(hours));
    r = r.wrapping_mul(60).wrapping_add(u64::from(minutes));
    r = r.wrapping_mul(60).wrapping_add(u64::from(seconds));
    r.wrapping_mul(1000).wrapping_add(u64::from(ms))
}

/// date_time.cpp's `split_time`: (years, months, days, hours, minutes, seconds,
/// ms).
pub fn split_time(mut time: u64) -> (u32, u32, u32, u32, u32, u32, u32) {
    let ms = (time % 1000) as u32;
    time /= 1000;
    let seconds = (time % 60) as u32;
    time /= 60;
    let minutes = (time % 60) as u32;
    time /= 60;
    let hours = (time % 24) as u32;
    time /= 24;
    let p0 = time / (400 * 365 + 100 - 4 + 1);
    time -= p0 * (400 * 365 + 100 - 4 + 1);
    let p1 = time / (100 * 365 + 25 - 1);
    time -= p1 * (100 * 365 + 25 - 1);
    let p2 = time / (4 * 365 + 1);
    time -= p2 * (4 * 365 + 1);
    let p3 = (time / 365).min(3);
    time -= p3 * 365;
    let years = (400 * p0 + 100 * p1 + 4 * p2 + p3 + 1) as u32;
    time += 1;
    let extra = leap(years);
    let month_days: [u64; 11] = [31, 28 + extra, 31, 30, 31, 30, 31, 31, 30, 31, 30];
    let mut months = 1u32;
    for d in month_days {
        if time <= d {
            break;
        }
        time -= d;
        months += 1;
    }
    (years, months, time as u32, hours, minutes, seconds, ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_and_back() {
        assert_eq!(generate_time(1, 1, 1, 0, 0, 0, 0), 0);
        assert_eq!(generate_time(1, 1, 1, 1, 2, 3, 4), 3_723_004);
        for date in [
            (2012, 5, 1, 5, 30, 0, 0),
            (2012, 2, 29, 23, 59, 59, 999),
            (2011, 12, 31, 0, 0, 0, 1),
            (2000, 3, 1, 12, 0, 0, 0),
            (1900, 3, 1, 0, 0, 0, 0),
            (1, 1, 1, 0, 0, 0, 0),
        ] {
            let time = generate_time(date.0, date.1, date.2, date.3, date.4, date.5, date.6);
            assert_eq!(split_time(time), date);
        }
        // A day past February in a leap year and in a plain one.
        assert_eq!(
            generate_time(2012, 3, 1, 0, 0, 0, 0) - generate_time(2012, 2, 28, 0, 0, 0, 0),
            2 * 86_400_000
        );
        assert_eq!(
            generate_time(2011, 3, 1, 0, 0, 0, 0) - generate_time(2011, 2, 28, 0, 0, 0, 0),
            86_400_000
        );
    }
}
