//! The times S-100 files write, as seconds since 1970-01-01 UTC.

/// The number a run of decimal digits stands for.
fn digits(text: &[u8]) -> Option<i64> {
    text.iter().try_fold(0, |sum, byte| {
        byte.is_ascii_digit()
            .then(|| sum * 10 + i64::from(byte - b'0'))
    })
}

/// Seconds at midnight of a date of the Gregorian calendar, written `YYYYMMDD`.
fn date(text: &[u8]) -> Option<i64> {
    if text.len() != 8 {
        return None;
    }
    let (year, month, day) = (
        digits(&text[..4])?,
        digits(&text[4..6])?,
        digits(&text[6..])?,
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + i64::from(leap),
        _ => return None,
    };
    if !(1..=length).contains(&day) {
        return None;
    }
    // Days from 1 March of year 0, in which a leap day is the last of its year.
    let year = if month <= 2 { year - 1 } else { year };
    let since_march = (month + 9) % 12;
    let days =
        365 * year + year / 4 - year / 100 + year / 400 + (153 * since_march + 2) / 5 + day - 1;
    Some((days - 719_468) * 86_400)
}

/// Seconds into a day, written `HHMMSS`.
fn clock(text: &[u8]) -> Option<i64> {
    if text.len() != 6 {
        return None;
    }
    let (hour, minute, second) = (
        digits(&text[..2])?,
        digits(&text[2..4])?,
        digits(&text[4..])?,
    );
    (hour < 24 && minute < 60 && second < 61).then_some(hour * 3600 + minute * 60 + second)
}

/// A time of a step: `YYYYMMDDTHHMMSSZ`.
pub(crate) fn point(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?.as_bytes();
    if text.len() != 15 || text[8] != b'T' {
        return None;
    }
    Some(date(&text[..8])? + clock(&text[9..])?)
}

/// When a file was issued. Editions and publishers write `YYYYMMDD` or `YYYY-MM-DD`, and
/// `HHMMSSZ` or `HH:MM:SS.ffffff`, both UTC.
pub(crate) fn issued(day: &str, time: &str) -> Option<i64> {
    let day: Vec<u8> = day.bytes().filter(|b| *b != b'-').collect();
    let time: Vec<u8> = time.bytes().filter(|b| *b != b':').collect();
    Some(date(&day)? + clock(time.get(..6)?)?)
}
