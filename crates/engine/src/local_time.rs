//! Which time zone is shown, and the local time at a place (SPEC-0155).

use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use database::library::{FILE, Library};
use engine_api::{
    DisplayZone, LocalTime, LocalTimeError, LocalTimes, Position, ZoneChoice, ZoneFileOrigin,
    ZoneFileStatus, ZoneRule,
};
use navcore::date::DateKeeper;
use timezones::{BUILT_IN, MOST_BYTES, ZoneFile};

/// The name of the file of the data directory.
const ZONE_FILE: &str = "timezones.tzf";

/// The settings `display.time_zone` and `display.time_offset`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Display {
    pub choice: ZoneChoice,
    pub offset_minutes: i64,
}

/// The value of `display.time_zone`; the registry takes no other than these.
pub fn choice(text: &str) -> ZoneChoice {
    match text {
        "utc" => ZoneChoice::Utc,
        "arrival" => ZoneChoice::Arrival,
        "position" => ZoneChoice::Position,
        "fixed" => ZoneChoice::Fixed,
        _ => ZoneChoice::Computer,
    }
}

/// What decides the zone that is shown.
#[derive(Debug, Clone)]
pub struct Facts {
    pub choice: ZoneChoice,
    pub offset_minutes: i64,
    /// The name of the computer's zone.
    pub computer: Option<String>,
    /// The last own position, and whether it is fresh.
    pub position: Option<(Position, bool)>,
    /// The last point of the active course.
    pub arrival: Option<Position>,
    /// The engine's date.
    pub millis: Option<i64>,
}

/// The zone that screens show times in.
pub fn display(file: &ZoneFile, map: &impl ZoneAt, facts: &Facts) -> DisplayZone {
    let (rule, zone) = match facts.choice {
        ZoneChoice::Utc => (ZoneRule::Utc, None),
        ZoneChoice::Fixed => (ZoneRule::Fixed, None),
        ZoneChoice::Computer => computers(file, facts),
        ZoneChoice::Arrival => match facts.arrival {
            Some(position) => (ZoneRule::Arrival, Some(map.zone_of(position))),
            None => computers(file, facts),
        },
        ZoneChoice::Position => match facts.position {
            Some((position, fresh)) => (
                if fresh {
                    ZoneRule::Position
                } else {
                    ZoneRule::LastPosition
                },
                Some(map.zone_of(position)),
            ),
            None => computers(file, facts),
        },
    };
    let offset = match &zone {
        Some(zone) => facts
            .millis
            .and_then(|millis| file.offset(zone, millis.div_euclid(1000))),
        None if rule == ZoneRule::Fixed => {
            i32::try_from(facts.offset_minutes.saturating_mul(60)).ok()
        }
        None => Some(0),
    };
    let local_millis = facts
        .millis
        .zip(offset)
        .map(|(millis, offset)| millis.saturating_add(i64::from(offset) * 1000));
    DisplayZone {
        choice: facts.choice,
        rule,
        zone,
        offset,
        local_millis,
    }
}

/// The computer's zone, or UTC when its name is unknown or not in the file.
fn computers(file: &ZoneFile, facts: &Facts) -> (ZoneRule, Option<String>) {
    facts
        .computer
        .as_ref()
        .filter(|zone| file.offset(zone, 0).is_some())
        .map_or((ZoneRule::Utc, None), |zone| {
            (ZoneRule::Computer, Some(zone.clone()))
        })
}

/// The local time at a position at an instant.
pub fn at(
    file: &ZoneFile,
    position: Position,
    unix_millis: i64,
) -> Result<LocalTime, LocalTimeError> {
    let zone = file.zone_at(position);
    let offset = file
        .offset(zone, unix_millis.div_euclid(1000))
        .ok_or(LocalTimeError::OutOfRange)?;
    Ok(LocalTime {
        zone: zone.to_owned(),
        offset,
        local_millis: unix_millis.saturating_add(i64::from(offset) * 1000),
    })
}

/// The name of the computer's zone: the `TZ` variable where it names a zone of the file, else the
/// system's. `TZ` may also hold a path or a rule, which name none.
pub fn computer_zone(file: &ZoneFile, tz: Option<&str>, system: Option<String>) -> Option<String> {
    tz.map(|tz| tz.strip_prefix(':').unwrap_or(tz))
        .filter(|tz| file.offset(tz, 0).is_some())
        .map(str::to_owned)
        .or(system)
}

/// The name of this computer's zone now.
pub fn this_computer(file: &ZoneFile) -> Option<String> {
    computer_zone(
        file,
        std::env::var("TZ").ok().as_deref(),
        iana_time_zone::get_timezone().ok(),
    )
}

/// A time zone file and where it is from.
#[derive(Debug)]
struct InUse {
    file: ZoneFile,
    /// The last positions looked up and their zones: the own one and the arrival.
    looked: Mutex<Vec<(Position, String)>>,
    origin: ZoneFileOrigin,
    problem: Option<String>,
}

/// The time zone file in use, which an update replaces while it is read.
#[derive(Debug, Clone)]
pub struct Zones {
    in_use: Arc<Mutex<Arc<InUse>>>,
}

impl Zones {
    /// The built-in file, or the one of the data directory when it is good and was made later.
    /// Says what is wrong with one that is damaged.
    pub fn load(data: &Path) -> (Self, Option<String>) {
        let built_in = ZoneFile::read(BUILT_IN);
        let path: PathBuf = data.join(ZONE_FILE);
        let found = read(&path);
        let (in_use, problem) = match (found, built_in) {
            (Ok(Some(file)), Ok(own)) if file.made() <= own.made() => {
                ((own, ZoneFileOrigin::BuiltIn), None)
            }
            (Ok(Some(file)), _) => ((file, ZoneFileOrigin::DataDirectory), None),
            (Ok(None), Ok(own)) => ((own, ZoneFileOrigin::BuiltIn), None),
            (Err(why), Ok(own)) => (
                (own, ZoneFileOrigin::BuiltIn),
                Some(format!("{}: {why}", path.display())),
            ),
            // The tests of `timezones` read the built-in file: this is a broken build.
            (_, Err(why)) => (
                (ZoneFile::default(), ZoneFileOrigin::BuiltIn),
                Some(format!("the built-in time zone file: {why}")),
            ),
        };
        let (file, origin) = in_use;
        let in_use = InUse {
            file,
            looked: Mutex::default(),
            origin,
            problem: problem.clone(),
        };
        let zones = Self {
            in_use: Arc::new(Mutex::new(Arc::new(in_use))),
        };
        (zones, problem)
    }

    fn in_use(&self) -> Arc<InUse> {
        Arc::clone(&self.in_use.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The file in use now.
    pub fn file(&self) -> FileInUse {
        FileInUse(self.in_use())
    }

    pub fn status(&self) -> ZoneFileStatus {
        let in_use = self.in_use();
        ZoneFileStatus {
            rules_release: in_use.file.rules_release().to_owned(),
            map_release: in_use.file.map_release().to_owned(),
            made: in_use.file.made(),
            origin: in_use.origin,
            problem: in_use.problem.clone(),
        }
    }
}

/// The file in use, held while it is read.
pub struct FileInUse(Arc<InUse>);

/// What answers which zone a position is in.
pub trait ZoneAt {
    fn zone_of(&self, position: Position) -> String;
}

impl ZoneAt for FileInUse {
    fn zone_of(&self, position: Position) -> String {
        let mut looked = self.0.looked.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, zone)) = looked.iter().find(|(there, _)| *there == position) {
            return zone.clone();
        }
        let zone = self.0.file.zone_at(position).to_owned();
        if looked.len() >= 2 {
            looked.remove(0);
        }
        looked.push((position, zone.clone()));
        zone
    }
}

impl ZoneAt for ZoneFile {
    fn zone_of(&self, position: Position) -> String {
        self.zone_at(position).to_owned()
    }
}

impl std::ops::Deref for FileInUse {
    type Target = ZoneFile;

    fn deref(&self) -> &ZoneFile {
        &self.0.file
    }
}

/// The file at a path, `None` when there is none.
fn read(path: &Path) -> Result<Option<ZoneFile>, String> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(MOST_BYTES as u64 + 1).read_to_end(&mut bytes));
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(_) => ZoneFile::read(&bytes)
            .map(Some)
            .map_err(|error| error.to_string()),
    }
}

/// Local time for a data directory with no engine running on it.
#[derive(Debug)]
pub struct Standalone {
    data: PathBuf,
    zones: Zones,
    display: Display,
}

impl Standalone {
    pub fn open(data: &Path) -> Result<Self, String> {
        let registry =
            crate::config::registry().map_err(|_| "the settings of the app are badly defined")?;
        // Also says that the directory is not one.
        crate::config::load(&registry, data)?;
        let (display, _) = crate::config::display_zone(&registry, data, Display::default());
        let (zones, _) = Zones::load(data);
        Ok(Self {
            data: data.to_owned(),
            zones,
            display,
        })
    }

    /// The last point of the course saved in the library, if there is a library.
    fn arrival(&self) -> Option<Position> {
        if !self.data.join(FILE).exists() {
            return None;
        }
        let course = Library::open(&self.data).ok()?.active_course().ok()??;
        course.points.last().map(|point| point.position)
    }
}

impl LocalTimes for Standalone {
    fn display_zone(&self) -> DisplayZone {
        let facts = Facts {
            choice: self.display.choice,
            offset_minutes: self.display.offset_minutes,
            computer: this_computer(&self.zones.file()),
            position: None,
            arrival: self.arrival(),
            millis: self.now(),
        };
        let file = self.zones.file();
        display(&file, &file, &facts)
    }

    fn local_time(
        &self,
        position: Position,
        unix_millis: i64,
    ) -> Result<LocalTime, LocalTimeError> {
        at(&self.zones.file(), position, unix_millis)
    }

    fn now(&self) -> Option<i64> {
        // No satellite is heard here: the computer's clock, unless it is before the build.
        DateKeeper::new(crate::inputs::built_at())
            .date(
                crate::inputs::monotonic(std::time::Duration::ZERO),
                Some(crate::inputs::computer_clock()),
            )
            .millis
    }

    fn zone_file(&self) -> ZoneFileStatus {
        self.zones.status()
    }
}

#[cfg(test)]
mod tests;
