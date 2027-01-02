//! The commands on the waypoints and routes of a data directory (SPEC-0103, criterion 14).

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use engine_api::{
    Id, LibraryChange, LibraryRead, MAX_GPX_BYTES, Position, Report, Thinning, When, utc_text,
};

use crate::{USAGE, say};

/// What to do with the data directory instead of running the engine.
pub enum Command {
    Values(crate::values::Request),
    Variation(Position, Option<When>),
    /// Local time and the time zone file (SPEC-0155).
    Time(crate::time::Request),
    Sun(crate::sun::Request),
    /// The magnetic model and its update (SPEC-0174).
    Magnetic(crate::variation::Model),
    /// The forecasts (SPEC-0220).
    Forecast(crate::forecast::Request),
    /// The tide stations (SPEC-0256).
    Tide(crate::tide::Request),
    /// The download jobs (SPEC-0263).
    Job(crate::job::Request),
    /// The mail account.
    Mail(crate::mail::Request),
    Waypoints,
    Routes,
    Tracks,
    Import(PathBuf),
    Export(crate::values::Export),
    Delete(Id),
    /// Taking away the points of a track that add nothing (SPEC-0371).
    Thin(Id, Box<Thin>),
    /// What a setting or a field means (SPEC-0250).
    Describe(crate::describe::Request),
    /// A picture of a chart cell (SPEC-0270).
    Chart(Box<crate::chart::Request>),
    /// NOAA's catalogue of charts (SPEC-0285).
    Catalogue(Option<engine_api::Area>),
    /// The coarse world map of an area (SPEC-0286).
    WorldMap(engine_api::Area, u8),
}

/// The command of a name and the arguments after it.
pub fn command(name: &OsStr, rest: Vec<OsString>) -> Result<Command, String> {
    let wrong = || format!("wrong arguments for {}\n{USAGE}", name.to_string_lossy());
    let none = |command| rest.is_empty().then_some(command).ok_or_else(wrong);
    let one = || match rest.as_slice() {
        [one] => Ok(one),
        _ => Err(wrong()),
    };
    match name.to_str() {
        Some("values") => crate::values::request(&rest)
            .map(Command::Values)
            .ok_or_else(wrong),
        Some("variation") => crate::variation::request(&rest)
            .map(|(position, date)| Command::Variation(position, date))
            .ok_or_else(wrong),
        Some("catalogue") => crate::catalogue::request(&rest)
            .map(Command::Catalogue)
            .ok_or_else(wrong),
        Some("world-map") => crate::world::request(&rest)
            .map(|(area, level)| Command::WorldMap(area, level))
            .ok_or_else(wrong),
        Some("chart") => crate::chart::request(&rest)
            .map(|request| Command::Chart(Box::new(request)))
            .ok_or_else(wrong),
        Some("describe") => crate::describe::request(&rest)
            .map(Command::Describe)
            .ok_or_else(wrong),
        Some("magnetic") => crate::variation::model_request(&rest)
            .map(Command::Magnetic)
            .ok_or_else(wrong),
        Some("time") => crate::time::request(&rest)
            .map(Command::Time)
            .ok_or_else(wrong),
        Some("sun") => crate::sun::request(&rest)
            .map(Command::Sun)
            .ok_or_else(wrong),
        Some("timezones") => match one()?.to_str() {
            Some("status") => Ok(Command::Time(crate::time::Request::Status)),
            Some("update") => Ok(Command::Time(crate::time::Request::Update)),
            _ => Err(wrong()),
        },
        Some("waypoints") => none(Command::Waypoints),
        Some("forecasts") => none(Command::Forecast(crate::forecast::Request::List)),
        Some("forecast") => crate::forecast::request(&rest)
            .map(Command::Forecast)
            .ok_or_else(wrong),
        Some("tide") => crate::tide::request(&rest)
            .map(Command::Tide)
            .ok_or_else(wrong),
        Some("mail") => crate::mail::request(&rest)
            .map(Command::Mail)
            .ok_or_else(wrong),
        Some("jobs") => none(Command::Job(crate::job::Request::List)),
        Some("job") => crate::job::request(&rest)
            .map(Command::Job)
            .ok_or_else(wrong),
        Some("policy") => none(Command::Job(crate::job::Request::Policy)),
        Some(word @ ("connection" | "allow" | "allowance" | "budget" | "situation")) => {
            crate::job::change(word, &rest)
                .map(Command::Job)
                .ok_or_else(wrong)
        }
        Some("routes") => none(Command::Routes),
        Some("tracks") => none(Command::Tracks),
        Some("import") => Ok(Command::Import(one()?.into())),
        Some("export") => {
            crate::values::export(&rest)
                .map(Command::Export)
                .map_err(|why| match why {
                    crate::values::Wrong::Arguments => wrong(),
                    crate::values::Wrong::Id(text) => format!("not an id: {text}"),
                })
        }
        Some("delete") => Ok(Command::Delete(id(one()?)?)),
        Some("thin") => {
            let (first, options) = rest.split_first().ok_or_else(wrong)?;
            let thin = thin(options).ok_or_else(wrong)?;
            Ok(Command::Thin(id(first)?, Box::new(thin)))
        }
        _ => Err(format!(
            "not an argument: {}\n{USAGE}",
            name.to_string_lossy()
        )),
    }
}

/// The rule of `thin`, with its `--before` as it was typed.
#[derive(Debug)]
pub struct Thin {
    tolerance: f64,
    every: u32,
    before: Option<When>,
}

/// The options after the id of `thin`; 10 m and 600 s when they are not given.
fn thin(options: &[OsString]) -> Option<Thin> {
    let mut thin = Thin {
        tolerance: 10.0,
        every: 600,
        before: None,
    };
    let mut options = options.iter();
    while let Some(option) = options.next() {
        let value = options.next()?.to_str()?;
        match option.to_str()? {
            "--tolerance" => thin.tolerance = value.parse().ok()?,
            "--every" => thin.every = value.parse().ok()?,
            "--before" => thin.before = Some(crate::values::time(value, "T00:00:00Z")?),
            _ => return None,
        }
    }
    Some(thin)
}

fn id(text: &OsStr) -> Result<Id, String> {
    text.to_str()
        .and_then(Id::parse)
        .ok_or_else(|| format!("not an id: {}", text.to_string_lossy()))
}

pub fn run(data: &Path, command: &Command) -> Result<(), String> {
    let mut library = engine::library(data).map_err(|error| error.to_string())?;
    let failed = |error: engine_api::LibraryError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match command {
        Command::Waypoints => {
            library
                .waypoints()
                .map_err(failed)?
                .iter()
                .try_for_each(|waypoint| {
                    writeln!(
                        out,
                        "{} {:.6} {:.6} deg {}",
                        waypoint.id,
                        waypoint.data.position.latitude_degrees(),
                        waypoint.data.position.longitude_degrees(),
                        shown(&waypoint.data.name)
                    )
                })
        }
        Command::Routes => library
            .routes()
            .map_err(failed)?
            .iter()
            .try_for_each(|route| {
                writeln!(
                    out,
                    "{} {} {:.0} m {}",
                    route.id,
                    count(route.points, "point"),
                    route.length,
                    shown(&route.name)
                )
            }),
        Command::Tracks => library
            .tracks()
            .map_err(failed)?
            .iter()
            .try_for_each(|track| {
                writeln!(
                    out,
                    "{} {} {} {}{}",
                    track.id,
                    count(usize::try_from(track.points).unwrap_or(usize::MAX), "point"),
                    track.from.map_or_else(|| "-".to_owned(), utc_text),
                    shown(&track.name),
                    if track.current { " (current)" } else { "" }
                )
            }),
        Command::Import(path) => {
            let at = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
            // One byte more than may be imported says that there is more.
            let most = u64::try_from(MAX_GPX_BYTES).map_or(u64::MAX, |most| most + 1);
            let mut bytes = Vec::new();
            File::open(path)
                .and_then(|file| file.take(most).read_to_end(&mut bytes))
                .map_err(|error| at(&error))?;
            let report = library.import(&bytes).map_err(|error| at(&error))?;
            write_report(&mut out, &report)
        }
        Command::Export(_)
        | Command::Values(_)
        | Command::Variation(..)
        | Command::Time(_)
        | Command::Sun(_)
        | Command::Forecast(_)
        | Command::Tide(_)
        | Command::Job(_)
        | Command::Mail(_)
        | Command::Magnetic(_)
        | Command::Describe(_)
        | Command::Chart(_)
        | Command::Catalogue(_)
        | Command::WorldMap(..) => {
            return Err("not a command of the library".to_owned());
        }
        Command::Thin(id, thin) => {
            let before = match &thin.before {
                Some(when) => Some(crate::time::instant(data, when)?),
                None => None,
            };
            let rule = Thinning {
                tolerance: thin.tolerance,
                keep_every: thin.every,
                before,
            };
            let revision = library.track(id).map_err(failed)?.revision;
            let thinned = library.thin_track(id, revision, &rule).map_err(failed)?;
            writeln!(
                out,
                "removed {}",
                count(
                    usize::try_from(thinned.removed).unwrap_or(usize::MAX),
                    "point"
                )
            )
        }
        Command::Delete(id) => {
            library.delete(id).map_err(failed)?;
            Ok(())
        }
    };
    match written.and_then(|()| out.flush()) {
        // Nobody reads the output any more, which is no failure.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            say(&format!("the output could not be written: {error}"));
            Err("not done".to_owned())
        }
        _ => Ok(()),
    }
}

/// What an import did, then what it left out or changed, a line each.
fn write_report(out: &mut impl Write, report: &Report) -> io::Result<()> {
    let tracks = match report.tracks {
        0 => String::new(),
        tracks => format!(", {}", count(tracks, "track")),
    };
    writeln!(
        out,
        "added: {}, {}{tracks}",
        count(report.waypoints, "waypoint"),
        count(report.routes, "route")
    )?;
    if report.present > 0 {
        writeln!(out, "there already: {}", report.present)?;
    }
    for name in &report.renumbered {
        writeln!(
            out,
            "added with a new id, as the saved one differs: {}",
            shown(name)
        )?;
    }
    for why in &report.skipped {
        writeln!(out, "left out: {}", shown(why))?;
    }
    if report.dropped > 0 {
        writeln!(out, "not kept: {}", count(report.dropped, "other element"))?;
    }
    Ok(())
}

fn count(number: usize, thing: &str) -> String {
    let more = if number == 1 { "" } else { "s" };
    format!("{number} {thing}{more}")
}

/// A text from a file as one line that only says, and does nothing to a terminal.
pub fn shown(text: &str) -> String {
    text.chars()
        .map(|c| {
            // Line and paragraph separators, and the marks that turn the direction of text, can
            // make a line read as another.
            let breaks = matches!(
                c,
                '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            );
            if c.is_control() || breaks { ' ' } else { c }
        })
        .collect()
}
