//! Which time zone is shown, and the local time at a place (SPEC-0155).

use std::cell::OnceCell;
use std::cmp::Ordering;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use database::library::{FILE, Library};
use engine_api::JobRequest;
use engine_api::{Area, ZoneChange, ZoneCrossing, ZoneMap, ZoneMapError, ZoneMaps};
use engine_api::{
    DisplayZone, LocalTime, LocalTimes, Position, TimeRefused, UpdateError, Updated, ZoneChoice,
    ZoneFileOrigin, ZoneFileStatus, ZoneRule, ZoneUpdate,
};
use engine_api::{OFFSETS, When, WhenError, Zone, ZoneReading, offset_label, utc_millis};
use navcore::date::DateKeeper;
pub(crate) use timezones::BUILT_IN;
use timezones::{MOST_BYTES, Shown, ZoneFile};

use crate::download;

/// The name of the file of the data directory.
const ZONE_FILE: &str = "timezones.tzf";

/// Where the newest file is published (SPEC-0155): an asset of a fixed release of the repository,
/// the number being that of the file's format.
const PUBLISHED: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/download/timezones-v1/timezones.tzf"
);

/// The settings `display.time_zone`, `display.time_offset` and `display.zone_name`.
#[derive(Debug, Clone, Default)]
pub struct Display {
    pub choice: ZoneChoice,
    pub offset_minutes: i64,
    pub zone_name: Option<String>,
}

/// The value of `display.time_zone`; the registry takes no other than these.
pub fn choice(text: &str) -> ZoneChoice {
    match text {
        "utc" => ZoneChoice::Utc,
        "arrival" => ZoneChoice::Arrival,
        "position" => ZoneChoice::Position,
        "fixed" => ZoneChoice::Fixed,
        "named" => ZoneChoice::Named,
        _ => ZoneChoice::Computer,
    }
}

/// What decides the zone that is shown.
#[derive(Debug, Clone)]
pub struct Facts {
    pub choice: ZoneChoice,
    pub offset_minutes: i64,
    /// The zone that the settings name.
    pub zone_name: Option<String>,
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
        ZoneChoice::Named => match facts
            .zone_name
            .as_ref()
            .filter(|zone| file.offset(zone, 0).is_some())
        {
            Some(zone) => (ZoneRule::Named, Some(zone.clone())),
            None => computers(file, facts),
        },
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

/// `millis` where a calendar of four-digit years has it.
fn in_calendar(millis: i64) -> Result<i64, WhenError> {
    let first = utc_millis("0000-01-01T00:00:00Z");
    let last = utc_millis("9999-12-31T23:59:59.999Z");
    (first.is_some_and(|first| millis >= first) && last.is_some_and(|last| millis <= last))
        .then_some(millis)
        .ok_or(WhenError::OutOfRange)
}

/// The instant at which a clock of this offset shows `clock`.
fn by_offset(clock: i64, offset: i32) -> i64 {
    clock.saturating_sub(i64::from(offset) * 1000)
}

/// The instant at which a clock of a named zone shows `clock`.
fn by_rules(file: &ZoneFile, zone: &str, clock: i64) -> Result<i64, WhenError> {
    if file.offset(zone, 0).is_none() {
        return Err(WhenError::UnknownZone(zone.to_owned()));
    }
    let reading = |by: i32, offset: i32| ZoneReading {
        at: by_offset(clock, by),
        offset,
    };
    match file.shown(zone, clock.div_euclid(1000)) {
        None => Err(WhenError::OutOfRange),
        Some(Shown::Once(offset)) => Ok(by_offset(clock, offset)),
        // By the other side's offset the clock of each side shows the time it is moved to.
        Some(Shown::Never { before, after }) => Err(WhenError::Skipped {
            before: reading(after, before),
            after: reading(before, after),
        }),
        Some(Shown::Twice { before, after }) => Err(WhenError::Repeated {
            earlier: reading(before, before),
            later: reading(after, after),
        }),
    }
}

/// What the times of one request are resolved with. Now and what decides the display zone are
/// read only for a time that needs them, and once: every "now" of a request is the same instant.
pub struct Asking<N, F> {
    now: OnceCell<Option<i64>>,
    facts: OnceCell<Facts>,
    read_now: N,
    read_facts: F,
}

impl<N: Fn() -> Option<i64>, F: Fn(Option<i64>) -> Facts> Asking<N, F> {
    pub fn new(read_now: N, read_facts: F) -> Self {
        Self {
            now: OnceCell::new(),
            facts: OnceCell::new(),
            read_now,
            read_facts,
        }
    }

    fn now(&self) -> Option<i64> {
        *self.now.get_or_init(&self.read_now)
    }

    fn facts(&self) -> &Facts {
        self.facts.get_or_init(|| (self.read_facts)(self.now()))
    }

    /// The instant a time means (SPEC-0293).
    pub fn instant(&self, file: &ZoneFile, when: &When) -> Result<i64, WhenError> {
        let (clock, zone) = match when {
            When::Now => return in_calendar(self.now().ok_or(WhenError::UnknownDate)?),
            When::FromNow(span) => {
                let now = self.now().ok_or(WhenError::UnknownDate)?;
                return in_calendar(now.checked_add(*span).ok_or(WhenError::OutOfRange)?);
            }
            When::Utc(millis) => return in_calendar(*millis),
            When::Local { clock, zone } => (in_calendar(*clock)?, zone),
        };
        let found = match zone {
            Zone::Named(name) => by_rules(file, name, clock)?,
            Zone::At(position) => by_rules(file, file.zone_at(*position), clock)?,
            Zone::Offset(offset) => {
                if !OFFSETS.contains(offset) {
                    return Err(WhenError::Offset);
                }
                by_offset(clock, *offset)
            }
            Zone::NamedOffset { name, offset } => {
                if !OFFSETS.contains(offset) {
                    return Err(WhenError::Offset);
                }
                let found = by_offset(clock, *offset);
                match file.offset(name, found.div_euclid(1000)) {
                    Some(there) if there == *offset => found,
                    _ if file.offset(name, 0).is_none() => {
                        return Err(WhenError::UnknownZone(name.clone()));
                    }
                    _ => return Err(WhenError::WrongOffset),
                }
            }
            Zone::Display => {
                let shown = display(file, file, self.facts());
                match (shown.zone, shown.offset) {
                    (Some(name), _) => by_rules(file, &name, clock)?,
                    (None, offset) => by_offset(clock, offset.ok_or(WhenError::Offset)?),
                }
            }
        };
        in_calendar(found)
    }

    /// The local time of a zone at an instant.
    pub fn time_in(
        &self,
        file: &ZoneFile,
        zone: &Zone,
        unix_millis: i64,
    ) -> Result<LocalTime, WhenError> {
        let seconds = in_calendar(unix_millis)?.div_euclid(1000);
        let named = |name: &str| {
            file.offset(name, seconds)
                .map(|offset| (name.to_owned(), offset))
                .ok_or_else(|| WhenError::UnknownZone(name.to_owned()))
        };
        let fixed = |offset: i32| (offset_label(offset), offset);
        let (zone, offset) = match zone {
            Zone::Named(name) => named(name)?,
            Zone::NamedOffset { name, offset } => {
                let found = named(name)?;
                if found.1 != *offset {
                    return Err(WhenError::WrongOffset);
                }
                found
            }
            Zone::At(position) => named(file.zone_at(*position))?,
            Zone::Offset(offset) if OFFSETS.contains(offset) => fixed(*offset),
            Zone::Offset(_) => return Err(WhenError::Offset),
            Zone::Display => {
                let shown = display(file, file, self.facts());
                match (shown.zone, shown.offset) {
                    (Some(name), _) => named(&name)?,
                    (None, offset) => fixed(offset.ok_or(WhenError::Offset)?),
                }
            }
        };
        Ok(LocalTime {
            zone,
            offset,
            local_millis: unix_millis.saturating_add(i64::from(offset) * 1000),
        })
    }
}

/// Resolves the times of a request with no running engine. The settings and the zone file are
/// read only for a time that needs them, and once.
pub fn resolver(data: &Path) -> impl Fn(&str, When) -> Result<i64, TimeRefused> + '_ {
    let open = OnceCell::new();
    let now = OnceCell::new();
    let facts = OnceCell::new();
    move |what, when| {
        let found = match when {
            When::Utc(millis) => in_calendar(millis),
            _ => open
                .get_or_init(|| Standalone::open(data))
                .as_ref()
                .map_err(|why| WhenError::Unavailable(why.clone()))
                .and_then(|times| {
                    let file = times.zones.file();
                    let read_now = || *now.get_or_init(|| times.now());
                    let read_facts =
                        |millis| facts.get_or_init(|| times.facts(&file, millis)).clone();
                    Asking::new(read_now, read_facts).instant(&file, &when)
                }),
        };
        found.map_err(|why| TimeRefused {
            what: what.to_owned(),
            why,
        })
    }
}

/// [`resolver`] for one time of a data directory.
pub fn at_data(data: &Path, what: &str, when: When) -> Result<i64, TimeRefused> {
    resolver(data)(what, when)
}

/// The local time at a position at an instant.
pub fn at(file: &ZoneFile, position: Position, unix_millis: i64) -> Result<LocalTime, WhenError> {
    let zone = file.zone_at(position);
    let offset = file
        .offset(zone, unix_millis.div_euclid(1000))
        .ok_or(WhenError::OutOfRange)?;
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
    data: PathBuf,
    /// Where an update fetches from, and whether only HTTPS is followed.
    from: (String, bool),
    /// When the file of the data directory was written, as it was when `in_use` was read.
    seen: Arc<Mutex<Option<SystemTime>>>,
    /// Held while an update runs, so that two do not write at once.
    updating: Arc<Mutex<()>>,
}

impl Zones {
    /// The built-in file, or the one of the data directory when it is good and was made later.
    /// Says what is wrong with one that is damaged.
    pub fn load(data: &Path) -> (Self, Option<String>) {
        // Taken before the file is read, so that a change meanwhile is seen at the next look.
        let seen = written_at(data);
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
            data: data.to_owned(),
            from: (PUBLISHED.to_owned(), true),
            seen: Arc::new(Mutex::new(seen)),
            updating: Arc::default(),
        };
        (zones, problem)
    }

    /// Fetches from another address, as the tests do.
    #[cfg(test)]
    pub(crate) fn fetching_from(mut self, address: String, https_only: bool) -> Self {
        self.from = (address, https_only);
        self
    }

    /// Reads the file again when it was written since, so that what a download job or another
    /// process saved is in use (SPEC-0266).
    pub fn look(&self) {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let written = written_at(&self.data);
        if written != *seen {
            let read = Self::load(&self.data).0.in_use();
            *self.in_use.lock().unwrap_or_else(PoisonError::into_inner) = read;
            *seen = written;
        }
    }

    /// [`Zones::update`] asked for by hand, kept as a job while it runs (SPEC-0268).
    pub fn update_by_hand(&self) -> Result<Updated, UpdateError> {
        crate::jobs::tracked(
            &self.data,
            &JobRequest::TimeZones,
            |watch| {
                watch(0, 1);
                self.update()
            },
            crate::jobs::zones_ended,
        )
    }

    /// Fetches the published file, checks it whole, saves it and uses it (SPEC-0155).
    pub fn update(&self) -> Result<Updated, UpdateError> {
        let _one = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.data.join(ZONE_FILE);
        let published =
            download::published::of(&self.from.0, self.from.1).map_err(UpdateError::Fetch)?;
        // Nothing is fetched that is here already (SPEC-0292).
        let sound = |bytes: &[u8]| ZoneFile::read(bytes).is_ok();
        let most = MOST_BYTES as u64;
        if published.is_some_and(|wanted| {
            download::published::held(&wanted, &path, most, sound, Some(BUILT_IN))
        }) {
            return Ok(Updated::UpToDate);
        }
        let bytes = download::fetch(&self.from.0, self.from.1, most).map_err(UpdateError::Fetch)?;
        if published.is_some_and(|wanted| download::published::hash(&bytes) != wanted) {
            return Err(UpdateError::Refused(
                "it does not have the published SHA-256".to_owned(),
            ));
        }
        let file =
            ZoneFile::read(&bytes).map_err(|error| UpdateError::Refused(error.to_string()))?;
        match file.made().cmp(&self.in_use().file.made()) {
            Ordering::Less => return Err(UpdateError::Older),
            Ordering::Equal => return Ok(Updated::UpToDate),
            Ordering::Greater => {}
        }
        download::save(&path, &bytes)
            .map_err(|error| UpdateError::NotSaved(format!("{}: {error}", path.display())))?;
        let in_use = InUse {
            file,
            looked: Mutex::default(),
            origin: ZoneFileOrigin::DataDirectory,
            problem: None,
        };
        *self.in_use.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(in_use);
        Ok(Updated::Replaced(self.status()))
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
    display: Mutex<Display>,
    /// Where the boat is, when whoever asks knows it.
    position: Option<Position>,
}

impl Standalone {
    /// With where the boat is, for a display zone that follows it.
    pub(crate) fn at_position(self, position: Option<Position>) -> Self {
        Self { position, ..self }
    }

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
            display: Mutex::new(display),
            position: None,
        })
    }

    /// One request's clocks.
    fn asking<'a>(
        &'a self,
        file: &'a ZoneFile,
    ) -> Asking<impl Fn() -> Option<i64> + 'a, impl Fn(Option<i64>) -> Facts + 'a> {
        Asking::new(|| self.now(), |millis| self.facts(file, millis))
    }

    fn facts(&self, file: &ZoneFile, millis: Option<i64>) -> Facts {
        let display = self.display.lock().unwrap_or_else(PoisonError::into_inner);
        Facts {
            choice: display.choice,
            offset_minutes: display.offset_minutes,
            zone_name: display.zone_name.clone(),
            computer: this_computer(file),
            position: self.position.map(|at| (at, true)),
            arrival: self.arrival(),
            millis,
        }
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
        let file = self.zones.file();
        display(&file, &file, &self.facts(&file, self.now()))
    }

    fn instant(&self, when: &When) -> Result<i64, WhenError> {
        let file = self.zones.file();
        self.asking(&file).instant(&file, when)
    }

    fn time_in(&self, zone: &Zone, when: &When) -> Result<LocalTime, WhenError> {
        let file = self.zones.file();
        let asking = self.asking(&file);
        asking.time_in(&file, zone, asking.instant(&file, when)?)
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

impl ZoneMaps for Standalone {
    fn zone_map(&self, area: &Area, when: &When) -> Result<ZoneMap, ZoneMapError> {
        let at = self.instant(when).map_err(|why| refused("when", why))?;
        crate::zone_map::map(&self.zones.file(), area, at)
    }

    fn zone_map_within(
        &self,
        corners: &[Position; 4],
        when: &When,
    ) -> Result<ZoneMap, ZoneMapError> {
        let at = self.instant(when).map_err(|why| refused("when", why))?;
        crate::zone_map::map_within(&self.zones.file(), corners, at)
    }

    fn next_zone_change(
        &self,
        position: Position,
        when: &When,
    ) -> Result<Option<ZoneChange>, ZoneMapError> {
        let at = self.instant(when).map_err(|why| refused("when", why))?;
        Ok(crate::zone_map::next_change(
            &self.zones.file(),
            position,
            at,
        ))
    }

    fn zone_crossings(
        &self,
        route: &[Position],
        departure: &When,
        speed: f64,
    ) -> Result<Vec<ZoneCrossing>, ZoneMapError> {
        let at = self
            .instant(departure)
            .map_err(|why| refused("departure", why))?;
        crate::zone_map::crossings(&self.zones.file(), route, at, speed)
    }
}

pub(crate) fn refused(what: &str, why: WhenError) -> ZoneMapError {
    ZoneMapError::Time(TimeRefused {
        what: what.to_owned(),
        why,
    })
}

/// Saves a named zone as the display zone in `display.toml`, keeping what else is there.
pub(crate) fn save_display_zone(data: &Path, file: &ZoneFile, zone: &str) -> Result<(), String> {
    if file.offset(zone, 0).is_none() {
        return Err(format!("there is no time zone {zone}"));
    }
    let path = data.join("display.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !document.contains_key("schema") {
        document["schema"] = toml_edit::value(1);
    }
    document["time_zone"] = toml_edit::value("named");
    document["zone_name"] = toml_edit::value(zone);
    download::save(&path, document.to_string().as_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))
}

impl ZoneUpdate for Standalone {
    fn set_display_zone(&self, zone: &str) -> Result<(), String> {
        save_display_zone(&self.data, &self.zones.file(), zone)?;
        let mut display = self.display.lock().unwrap_or_else(PoisonError::into_inner);
        display.choice = ZoneChoice::Named;
        display.zone_name = Some(zone.to_owned());
        Ok(())
    }

    fn update_zone_file(&self) -> Result<Updated, UpdateError> {
        self.zones.update_by_hand()
    }
}

fn written_at(data: &Path) -> Option<SystemTime> {
    std::fs::metadata(data.join(ZONE_FILE))
        .and_then(|file| file.modified())
        .ok()
}

#[cfg(test)]
mod tests;
