//! The `time` and `timezones status` commands (SPEC-0155).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use engine_api::{
    LocalTimes, Position, Updated, When, Zone, ZoneFileOrigin, ZoneUpdate, offset_label, utc_text,
};

/// What is asked.
pub enum Request {
    /// The time in the display zone, or at a place.
    Time(Option<Position>),
    /// The time zone file in use.
    Status,
    /// Fetch a newer one.
    Update,
}

/// `time [LAT LON]`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    match words.as_slice() {
        [] => Some(Request::Time(None)),
        [latitude, longitude] => {
            Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?)
                .ok()
                .map(|position| Request::Time(Some(position)))
        }
        _ => None,
    }
}

/// A local time, as milliseconds of a clock showing it, as `YYYY-MM-DD HH:MM`.
pub(crate) fn written(local_millis: i64) -> String {
    let text = utc_text(local_millis);
    let (date, time) = text.split_once('T').unwrap_or((&text, ""));
    let minutes = time.get(..5).unwrap_or(time);
    format!("{date} {minutes}")
}

/// The day of an instant in seconds since 1970, as `YYYY-MM-DD`.
fn day(seconds: u64) -> String {
    let millis = i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX);
    let text = utc_text(millis);
    text.split_once('T')
        .map_or(text.clone(), |(date, _)| date.to_owned())
}

/// The instant a time that was typed means.
pub(crate) fn instant(data: &Path, when: &When) -> Result<i64, String> {
    match when {
        When::Utc(millis) => Ok(*millis),
        _ => engine::local_times(data)?
            .instant(when)
            .map_err(|error| error.to_string()),
    }
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let times = engine::local_times(data)?;
    let status = times.zone_file();
    if let Some(problem) = &status.problem {
        crate::say(problem);
    }
    let line = match request {
        Request::Time(None) => {
            let zone = times.display_zone();
            let mut line = zone
                .local_millis
                .map_or_else(|| "no date".to_owned(), written);
            if let Some(offset) = zone.offset {
                line = format!("{line} {}", offset_label(offset));
            }
            if let Some(name) = zone.zone {
                line = format!("{line} {name}");
            }
            line
        }
        Request::Time(Some(position)) => {
            let Some(millis) = times.now() else {
                return Err("there is no date".to_owned());
            };
            let there = times
                .time_in(&Zone::At(*position), &When::Utc(millis))
                .map_err(|error| error.to_string())?;
            format!(
                "{} {} {}",
                written(there.local_millis),
                offset_label(there.offset),
                there.zone
            )
        }
        Request::Update => match times.update_zone_file() {
            Ok(Updated::UpToDate) => "the time zone file is up to date".to_owned(),
            Ok(Updated::Replaced(new)) => format!(
                "time zone file updated: rules {}, map {}, made {}",
                new.rules_release,
                new.map_release,
                day(new.made)
            ),
            Err(error) => return Err(error.to_string()),
        },
        Request::Status => {
            let origin = match status.origin {
                ZoneFileOrigin::BuiltIn => "built in",
                ZoneFileOrigin::DataDirectory => "from the data directory",
            };
            format!(
                "rules {}, map {}, made {}, {origin}",
                status.rules_release,
                status.map_release,
                day(status.made)
            )
        }
    };
    match writeln!(io::stdout(), "{line}") {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Err(format!("the output could not be written: {error}"))
        }
        _ => Ok(()),
    }
}
