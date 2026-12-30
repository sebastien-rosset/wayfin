//! The date and time of GPX, `xsd:dateTime`: with any fraction of a second and any offset.

use engine_api::utc_millis;

/// Milliseconds since 1970 of the text; without an offset it is UTC, as GPX says. A fraction
/// finer than a millisecond is cut off.
pub(super) fn millis(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, mut rest) = text.split_at_checked(19)?;
    let whole = utc_millis(&format!("{date}Z"))?;
    let mut fraction = 0;
    if let Some(digits) = rest.strip_prefix('.') {
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        if count == 0 {
            return None;
        }
        let mut place = 100;
        for digit in digits.bytes().take(count.min(3)) {
            fraction += i64::from(digit - b'0') * place;
            place /= 10;
        }
        rest = &digits[count..];
    }
    let offset = match rest.as_bytes() {
        [] | [b'Z'] => 0,
        [sign @ (b'+' | b'-'), h, t, b':', m, n] => {
            let two = |a: u8, b: u8| {
                (a.is_ascii_digit() && b.is_ascii_digit())
                    .then(|| i64::from(a - b'0') * 10 + i64::from(b - b'0'))
            };
            let (hours, minutes) = (two(*h, *t)?, two(*m, *n)?);
            if hours > 14 || minutes > 59 {
                return None;
            }
            let ahead = (hours * 60 + minutes) * 60_000;
            if *sign == b'-' { -ahead } else { ahead }
        }
        _ => return None,
    };
    Some(whole + fraction - offset)
}

#[cfg(test)]
mod tests {
    use super::millis;

    #[test]
    fn a_date_and_time_is_read_with_any_fraction_and_offset() {
        // SPEC-0103, criterion 16.
        let noon = millis("2024-03-01T12:00:00Z").unwrap();
        for same in [
            "2024-03-01T12:00:00",
            " 2024-03-01T12:00:00.000Z ",
            "2024-03-01T14:30:00+02:30",
            "2024-03-01T09:00:00-03:00",
            "2024-03-02T02:00:00+14:00",
            "2024-03-01T13:59:00+01:59",
        ] {
            assert_eq!(millis(same), Some(noon), "{same}");
        }
        assert_eq!(millis("2024-03-01T12:00:00.5Z"), Some(noon + 500));
        assert_eq!(millis("2024-03-01T12:00:00.123456Z"), Some(noon + 123));
        assert_eq!(millis("2024-03-01T12:00:00.07"), Some(noon + 70));
        for bad in [
            "",
            "2024-03-01",
            "2024-02-30T12:00:00Z",
            "2024-03-01T12:00:00.Z",
            "2024-03-01T12:00:00+2",
            "2024-03-01T12:00:00+15:00",
            "2024-03-01T12:00:00+01:60",
            "2024-03-01T12:00:00+0a:00",
            "2024-03-01T12:00:00+0::00",
            "2024-03-01T12:00:00z",
            "2024-03-01T12:00:0é0",
        ] {
            assert_eq!(millis(bad), None, "{bad}");
        }
    }
}
