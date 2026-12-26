//! The `variation` command (SPEC-0148, criterion 12).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_api::{Date, Magnetic, Position};

/// The position and date asked for; no date means today.
pub fn request(arguments: &[OsString]) -> Option<(Position, Option<Date>)> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    let (latitude, longitude, date) = match words.as_slice() {
        [latitude, longitude] => (latitude, longitude, None),
        [latitude, longitude, date] => (latitude, longitude, Some(day(date)?)),
        _ => return None,
    };
    let position = Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?).ok()?;
    Some((position, date))
}

/// A date as `YYYY-MM-DD`.
fn day(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    Date::from_day(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
}

/// Prints the variation at the position on the date.
pub fn run(data: &Path, position: Position, date: Option<Date>) -> Result<(), String> {
    let date = date.unwrap_or_else(|| {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Date::from_unix_seconds(i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
    });
    let magnetic = engine::magnetic(data);
    if let Some(problem) = magnetic.problem() {
        crate::say(problem);
    }
    let found = magnetic
        .variation(position, date)
        .map_err(|error| error.to_string())?;
    let model = magnetic.model(date).ok_or("there is no magnetic model")?;
    let degrees = found.variation.degrees();
    let side = if degrees < 0.0 { 'W' } else { 'E' };
    let mut line = format!(
        "variation {:.2} deg {side}, uncertainty {:.2} deg, {} until {:.0}",
        degrees.abs(),
        found.uncertainty.degrees(),
        model.name,
        model.valid_until
    );
    if found.out_of_date {
        line.push_str(", model out of date");
    }
    if found.compass_unreliable {
        line.push_str(", compass unreliable here");
    }
    match writeln!(io::stdout(), "{line}") {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Err(format!("the output could not be written: {error}"))
        }
        _ => Ok(()),
    }
}
