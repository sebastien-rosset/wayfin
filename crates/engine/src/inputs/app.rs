//! The position an application gives (SPEC-0345), taken as the line a receiver would send, so that
//! it is selected, aged and recorded as one is.

use std::f64::consts::TAU;

use engine_api::{AppFix, FixRefused};

/// The connection the application's position is of.
pub(super) const NAME: &str = "this device";

/// A fix older than this is not where the boat is, ms.
const OLDEST_MS: u64 = 10_000;

/// Metres a second in a knot.
const KNOT: f64 = 1852.0 / 3600.0;

/// A speed no boat makes, m/s.
const FASTEST: f64 = 100.0;

/// Whether a fix can be taken.
pub(crate) fn checked(fix: &AppFix) -> Result<(), FixRefused> {
    if fix
        .speed
        .is_some_and(|speed| !(0.0..=FASTEST).contains(&speed))
    {
        return Err(FixRefused::Value("speed"));
    }
    if fix
        .course
        .is_some_and(|course| !(0.0..TAU).contains(&course))
    {
        return Err(FixRefused::Value("course"));
    }
    if fix.age_ms > OLDEST_MS {
        return Err(FixRefused::Old);
    }
    Ok(())
}

/// Degrees and minutes as a sentence writes them, and the hemisphere.
fn angle(degrees: f64, width: usize, positive: char, negative: char) -> String {
    // In ten thousandths of a minute, so that no minute is rounded up to 60.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let all = (degrees.abs() * 600_000.0).round() as u64;
    let (whole, rest) = (all / 600_000, all % 600_000);
    let side = if degrees < 0.0 { negative } else { positive };
    format!(
        "{whole:0width$}{:02}.{:04},{side}",
        rest / 10_000,
        rest % 10_000
    )
}

/// The fix as an RMC sentence without a time or a date: the application gives neither.
pub(super) fn sentence(fix: &AppFix) -> String {
    let latitude = angle(fix.position.latitude_degrees(), 2, 'N', 'S');
    let longitude = angle(fix.position.longitude_degrees(), 3, 'E', 'W');
    let speed = fix
        .speed
        .map_or_else(String::new, |speed| format!("{:.2}", speed / KNOT));
    let course = fix
        .course
        .map_or_else(String::new, |course| format!("{:.2}", course.to_degrees()));
    let body = format!("GNRMC,,A,{latitude},{longitude},{speed},{course},,,,A");
    let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    format!("${body}*{sum:02X}")
}
