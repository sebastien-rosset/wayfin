//! The `sun` command (SPEC-0304).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use engine_api::{Daylight, Position, SunEventKind, SunEvents, SunTimes, When, utc_text};

/// What is asked.
pub struct Request {
    position: Position,
    from: Option<When>,
    hours: i64,
}

/// `sun LAT LON [TIME] [--hours N]`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    let [latitude, longitude, rest @ ..] = words.as_slice() else {
        return None;
    };
    let position = Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?).ok()?;
    let (mut from, mut hours) = (None, 24);
    let mut words = rest.iter();
    while let Some(&word) = words.next() {
        match word {
            "--hours" => hours = words.next()?.parse().ok().filter(|hours| *hours >= 0)?,
            _ if from.is_none() => from = Some(word.parse().ok()?),
            _ => return None,
        }
    }
    Some(Request {
        position,
        from,
        hours,
    })
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let from = match &request.from {
        Some(from) => crate::time::instant(data, from)?,
        None => crate::forecast::now()?,
    };
    let to = from.saturating_add(request.hours.saturating_mul(3_600_000));
    let found = engine::sun_times(data)
        .sun_events(request.position, &When::Utc(from), &When::Utc(to))
        .map_err(|error| error.to_string())?;
    match write(&mut io::stdout().lock(), from, &found) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Err(format!("cannot write: {error}"))
        }
        _ => Ok(()),
    }
}

/// The light at the start, then a line for each event.
fn write(out: &mut impl Write, from: i64, found: &SunEvents) -> io::Result<()> {
    let light = match found.at_start {
        Daylight::Day => "day",
        Daylight::CivilTwilight => "civil twilight",
        Daylight::NauticalTwilight => "nautical twilight",
        Daylight::AstronomicalTwilight => "astronomical twilight",
        Daylight::Night => "night",
    };
    writeln!(out, "{} {light}", utc_text(from))?;
    found.events.iter().try_for_each(|event| {
        let kind = match event.kind {
            SunEventKind::AstronomicalDawn => "astronomical dawn",
            SunEventKind::NauticalDawn => "nautical dawn",
            SunEventKind::CivilDawn => "civil dawn",
            SunEventKind::Sunrise => "sunrise",
            SunEventKind::Sunset => "sunset",
            SunEventKind::CivilDusk => "civil dusk",
            SunEventKind::NauticalDusk => "nautical dusk",
            SunEventKind::AstronomicalDusk => "astronomical dusk",
        };
        writeln!(out, "  {} {kind}", utc_text(event.time))
    })
}
