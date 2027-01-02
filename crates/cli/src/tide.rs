//! The commands on the tide stations of a data directory (SPEC-0256).

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use engine_api::{
    Area, TideChange, TideError, TideEvent, TideEventKind, TideKind, TideRead, TideSource,
    TideStation, TidesDownloaded, When, utc_text,
};

use crate::library::shown;
use crate::say;

#[cfg(test)]
mod tests;

const HOUR: i64 = 3_600_000;

/// What is asked.
pub enum Request {
    Download(Area, TideSource),
    Import(PathBuf, Area),
    Stations(Area),
    /// A station, from a time or now, for some hours, every so many minutes.
    At(String, Option<When>, i64, i64),
    /// The events of a station, from a time or now, for some hours.
    Events(String, Option<When>, i64),
}

const EVERYWHERE: Area = Area {
    south: -90.0,
    north: 90.0,
    west: -180.0,
    east: 180.0,
};

/// `tide download SOUTH WEST NORTH EAST [--source noaa|openwaters]`,
/// `tide import FILE [SOUTH WEST NORTH EAST]`, `tide stations [SOUTH WEST NORTH EAST]`,
/// `tide at ID [TIME] [--hours N] [--step MINUTES]` or `tide events ID [TIME] [--hours N]`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let words: Vec<&str> = arguments
        .iter()
        .map(|a| a.to_str())
        .collect::<Option<_>>()?;
    match words.split_first()? {
        (&"download", rest) => {
            let (rest, source) = match rest {
                [rest @ .., "--source", source] => (
                    rest,
                    match *source {
                        "automatic" => TideSource::Automatic,
                        "noaa" => TideSource::Noaa,
                        "openwaters" => TideSource::OpenWaters,
                        _ => return None,
                    },
                ),
                _ => (rest, TideSource::Automatic),
            };
            area(rest).map(|area| Request::Download(area, source))
        }
        (&"import", [file, rest @ ..]) => {
            let area = if rest.is_empty() {
                Some(EVERYWHERE)
            } else {
                area(rest)
            };
            area.map(|area| Request::Import((*file).into(), area))
        }
        (&"stations", []) => Some(Request::Stations(EVERYWHERE)),
        (&"stations", rest) => area(rest).map(Request::Stations),
        (&"at", rest) => at(rest),
        // The same words, without a step.
        (&"events", rest) if !rest.contains(&"--step") => match at(rest)? {
            Request::At(id, from, hours, _) => Some(Request::Events(id, from, hours)),
            _ => None,
        },
        _ => None,
    }
}

fn area(words: &[&str]) -> Option<Area> {
    let [south, west, north, east] = words else {
        return None;
    };
    let degrees = |word: &str| word.parse().ok();
    Some(Area {
        south: degrees(south)?,
        north: degrees(north)?,
        west: degrees(west)?,
        east: degrees(east)?,
    })
}

fn at(words: &[&str]) -> Option<Request> {
    let mut words = words.iter();
    let id = (*words.next()?).to_owned();
    let (mut time, mut hours, mut step) = (None, 24, 60);
    while let Some(&word) = words.next() {
        match word {
            "--hours" => hours = words.next()?.parse().ok().filter(|hours| *hours >= 0)?,
            "--step" => step = words.next()?.parse().ok().filter(|step| *step > 0)?,
            _ if time.is_none() => time = Some(word.parse().ok()?),
            _ => return None,
        }
    }
    Some(Request::At(id, time, hours, step))
}

/// The times from `from` for `hours` hours, every `step` minutes; one more than the engine takes
/// at most, so that it refuses a longer list.
fn times(from: i64, hours: i64, step: i64) -> Vec<i64> {
    let count = hours.saturating_mul(60) / step;
    (0..=count.min(100_000))
        .map(|n| from.saturating_add(n.saturating_mul(step).saturating_mul(HOUR / 60)))
        .collect()
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let mut tides = engine::tides(data).map_err(|error| error.to_string())?;
    let failed = |error: TideError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match request {
        Request::Download(area, source) => {
            let mut said = None;
            let done = tides
                .download(*area, *source, &mut |done, total| {
                    if let Some(line) = progress_line(&mut said, done, total) {
                        say(&line);
                    }
                    true
                })
                .map_err(failed)?;
            write_done(&mut out, &done)?
        }
        Request::Import(path, area) => {
            let database = read(path)?;
            let done = tides.import(&database, *area).map_err(failed)?;
            write_done(&mut out, &done)?
        }
        Request::Stations(area) => tides
            .stations(*area)
            .map_err(failed)?
            .iter()
            .try_for_each(|station| write_station(&mut out, station)),
        Request::Events(id, from, hours) => {
            let from = match from {
                Some(from) => crate::time::instant(data, from)?,
                None => crate::forecast::now()?,
            };
            let to = from.saturating_add(hours.saturating_mul(HOUR));
            let found = tides
                .events(id, &When::Utc(from), &When::Utc(to))
                .map_err(failed)?;
            write_station(&mut out, &found.station)
                .and_then(|()| write_events(&mut out, &found.events))
        }
        Request::At(id, from, hours, step) => {
            let from = match from {
                Some(from) => crate::time::instant(data, from)?,
                None => crate::forecast::now()?,
            };
            let asked = times(from, *hours, *step);
            let whens: Vec<When> = asked.iter().map(|&at| When::Utc(at)).collect();
            let found = tides.predict(id, &whens).map_err(failed)?;
            write_station(&mut out, &found.station)
                .and_then(|()| write_values(&mut out, found.station.kind, &asked, &found.values))
        }
    };
    written.map_err(|error| format!("cannot write: {error}"))
}

/// What to say of a download's progress: each count of stations once, when it is known how many
/// there are.
fn progress_line(said: &mut Option<usize>, done: usize, total: usize) -> Option<String> {
    (total > 0 && said.replace(done) != Some(done)).then(|| format!("{done} of {total}"))
}

/// The largest database file read; today's is about 10 MB.
const MOST_FILE: u64 = 256 << 20;

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |error: io::Error| format!("{}: {error}", path.display());
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(failed)?
        .take(MOST_FILE)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(bytes)
}

/// What a download or an import kept; an error when not every station was.
fn write_done(out: &mut impl Write, done: &TidesDownloaded) -> Result<io::Result<()>, String> {
    let summary = if done.current {
        "nothing new: this release is already imported".to_owned()
    } else {
        format!("{} stations kept", done.stations)
    };
    let written = writeln!(out, "{summary}").and_then(|()| {
        done.failed
            .iter()
            .try_for_each(|(id, why)| writeln!(out, "{}: {}", shown(id), shown(why)))
    });
    if done.unanswered {
        return Err("the server no longer answers; ask again later".to_owned());
    }
    if !done.failed.is_empty() {
        return Err("not every station was kept".to_owned());
    }
    Ok(written)
}

/// A line for each time: the height, or the speed and whether it floods or ebbs.
fn write_values(
    out: &mut impl Write,
    kind: TideKind,
    times: &[i64],
    values: &[f64],
) -> io::Result<()> {
    times.iter().zip(values).try_for_each(|(time, value)| {
        let (value, unit) = match kind {
            TideKind::Height => (*value, "m"),
            TideKind::Stream { .. } if *value < 0.0 => (-value, "m/s ebb"),
            TideKind::Stream { .. } => (*value, "m/s flood"),
        };
        writeln!(out, "  {} {value:.2} {unit}", utc_text(*time))
    })
}

/// A line for each event: when, what, and the height or the speed.
fn write_events(out: &mut impl Write, events: &[TideEvent]) -> io::Result<()> {
    events.iter().try_for_each(|event| {
        let what = match event.kind {
            TideEventKind::High => format!("high water {:.2} m", event.value),
            TideEventKind::Low => format!("low water {:.2} m", event.value),
            TideEventKind::Slack => "slack water".to_owned(),
            TideEventKind::MaxFlood => format!("maximum flood {:.2} m/s", event.value.abs()),
            TideEventKind::MaxEbb => format!("maximum ebb {:.2} m/s", event.value.abs()),
        };
        writeln!(out, "  {} {what}", utc_text(event.time))
    })
}

fn write_station(out: &mut impl Write, station: &TideStation) -> io::Result<()> {
    let kind = match station.kind {
        TideKind::Height => format!(
            "height above {}",
            shown(station.datum.as_deref().unwrap_or("?"))
        ),
        TideKind::Stream { flood, depth } => {
            let depth = depth.map_or_else(String::new, |depth| format!(" at {depth:.0} m deep"));
            format!("stream, flood {:.0} deg{depth}", flood.to_degrees())
        }
    };
    writeln!(
        out,
        "{} {:.4} {:.4} {kind}: {}",
        shown(&station.id),
        station.position.latitude_degrees(),
        station.position.longitude_degrees(),
        // The name is the server's text.
        shown(&station.name)
    )?;
    station
        .attribution
        .as_deref()
        .map_or(Ok(()), |text| writeln!(out, "  {}", shown(text)))
}
