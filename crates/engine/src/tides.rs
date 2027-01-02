//! The tide stations of a data directory (SPEC-0256): fetched from NOAA, kept, and predicted.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use database::tides::{Kept, Term, Tides as Store};
use engine_api::{
    Area, JobRequest, TideChange, TideError, TideEvent, TideEventKind, TideEvents, TideKind,
    TidePrediction, TideRead, TideRemoval, TideSource, TideStation, TidesDownloaded, When,
};
use envstore::harmonic::{Event, Harmonics, Kind};

use crate::download::{self, Failed};
use crate::forecast::line::{Line, pause};
use noaa::{Constants, Listed};

pub(crate) mod noaa;
pub(crate) mod openwaters;
mod package;
#[cfg(test)]
mod tests;

/// The most stations one download fetches: two requests each.
const MOST_STATIONS: usize = 500;

/// The most times one prediction is asked at.
const MOST_TIMES: usize = 100_000;

/// After this many stations in a row with no answer, the link is taken to be lost.
const UNANSWERED: u32 = 3;

/// The largest list of stations read; NOAA's are under 4 MB.
const MOST_LIST: u64 = 32 << 20;

/// The largest answer about one station.
const MOST_ONE: u64 = 1 << 20;

/// The largest list of releases, and the largest package, read.
const MOST_RELEASES: u64 = 8 << 20;
const MOST_PACKAGE: u64 = 64 << 20;

/// The longest the package may take: it is about 15 MB, and a marina's link slow.
const PACKAGE_WITHIN: Duration = Duration::from_secs(30 * 60);

/// Where stations are fetched from.
#[derive(Debug, Clone)]
pub(crate) struct Source {
    /// The address of NOAA's metadata service, without a slash at the end.
    pub address: String,
    /// The address of the npm registry, without a slash at the end.
    pub registry: String,
    pub https_only: bool,
    /// Between one request and the next.
    pub pause: Duration,
    /// Retries wait 2 and 8 times this (SPEC-0254).
    pub retry: Duration,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            address: "https://api.tidesandcurrents.noaa.gov/mdapi/prod/webapi".to_owned(),
            registry: "https://registry.npmjs.org".to_owned(),
            https_only: true,
            pause: Duration::from_millis(100),
            retry: Duration::from_secs(1),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Tides {
    store: Store,
    source: Source,
    data: PathBuf,
}

impl Tides {
    pub(crate) fn open(data: &Path) -> Result<Self, TideError> {
        Store::open(data).map(|store| Self {
            data: data.to_owned(),
            store,
            source: Source::default(),
        })
    }
}

impl Tides {
    /// A kept station and what predicts it.
    fn station(&self, id: &str) -> Result<(Kept, Harmonics), TideError> {
        let kept = self
            .store
            .station(id)?
            .ok_or_else(|| TideError::NotFound(id.to_owned()))?;
        let harmonics = harmonics(kept.mean, &kept.constituents).map_err(TideError::Unreadable)?;
        Ok((kept, harmonics))
    }
}

/// An area that can be asked about, or why it is not one.
pub(crate) fn checked(area: Area) -> Result<Area, TideError> {
    let latitude = |value: f64| (-90.0..=90.0).contains(&value);
    let longitude = |value: f64| (-180.0..=180.0).contains(&value);
    if latitude(area.south)
        && latitude(area.north)
        && area.south <= area.north
        && longitude(area.west)
        && longitude(area.east)
    {
        Ok(area)
    } else {
        Err(TideError::BadRequest("that is not an area".to_owned()))
    }
}

fn inside(area: Area, station: engine_api::Position) -> bool {
    let (latitude, longitude) = (station.latitude_degrees(), station.longitude_degrees());
    let east_of_west = longitude >= area.west;
    let west_of_east = longitude <= area.east;
    let across = if area.west <= area.east {
        east_of_west && west_of_east
    } else {
        east_of_west || west_of_east
    };
    (area.south..=area.north).contains(&latitude) && across
}

impl TideRead for Tides {
    fn stations(&self, area: Area) -> Result<Vec<TideStation>, TideError> {
        let area = checked(area)?;
        let mut stations = self.store.stations()?;
        stations.retain(|station| inside(area, station.position));
        Ok(stations)
    }

    fn predict(&self, id: &str, times: &[When]) -> Result<TidePrediction, TideError> {
        if times.len() > MOST_TIMES {
            return Err(TideError::BadRequest(format!(
                "more than {MOST_TIMES} times"
            )));
        }
        let resolve = crate::local_time::resolver(&self.data);
        let times = times
            .iter()
            .enumerate()
            .map(|(n, when)| resolve(&format!("time {}", n + 1), when.clone()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(TideError::Time)?;
        let (kept, harmonics) = self.station(id)?;
        if kept.offsets.is_some() {
            return Err(TideError::BadRequest(format!(
                "station {id} is subordinate: it gives highs and lows only, or slacks and maxima"
            )));
        }
        Ok(TidePrediction {
            station: kept.station,
            values: times.iter().map(|&time| harmonics.at(time)).collect(),
        })
    }

    fn events(&self, id: &str, from: &When, to: &When) -> Result<TideEvents, TideError> {
        let resolve = crate::local_time::resolver(&self.data);
        let from = resolve("from", from.clone()).map_err(TideError::Time)?;
        let to = resolve("to", to.clone()).map_err(TideError::Time)?;
        let (kept, harmonics) = self.station(id)?;
        let found = match (&kept.offsets, kept.station.kind) {
            (Some(offsets), _) => harmonics.subordinate(offsets, from, to),
            (None, TideKind::Height) => harmonics.highs_and_lows(from, to),
            (None, TideKind::Stream { .. }) => harmonics.slacks_and_maxima(from, to),
        };
        let events = found.ok_or_else(|| {
            TideError::BadRequest("the span is backwards or longer than 366 days".to_owned())
        })?;
        Ok(TideEvents {
            station: kept.station,
            events: events.into_iter().map(event).collect(),
        })
    }
}

fn event(Event { time, kind, value }: Event) -> TideEvent {
    let kind = match kind {
        Kind::High => TideEventKind::High,
        Kind::Low => TideEventKind::Low,
        Kind::Slack => TideEventKind::Slack,
        Kind::MaxFlood => TideEventKind::MaxFlood,
        Kind::MaxEbb => TideEventKind::MaxEbb,
    };
    TideEvent { time, kind, value }
}

/// The prediction of these constants, or what is wrong with them.
pub(crate) fn harmonics(mean: f64, constituents: &[Term]) -> Result<Harmonics, String> {
    if constituents.is_empty() {
        return Err("no constants".to_owned());
    }
    let mut harmonics = Harmonics::new(mean).ok_or("a mean that is not one of a tide")?;
    for Term {
        name,
        amplitude,
        phase,
        line,
    } in constituents
    {
        let added = match line {
            Some(line) => harmonics.add_line(name, line, *amplitude, *phase),
            None => harmonics.add(name, *amplitude, *phase),
        };
        if !added {
            return Err(format!("the constituent {name} cannot be used"));
        }
    }
    Ok(harmonics)
}

impl TideChange for Tides {
    fn download(
        &mut self,
        area: Area,
        from: TideSource,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError> {
        let data = self.data.clone();
        crate::jobs::tracked(
            &data,
            &JobRequest::Tides { area, source: from },
            |watch| {
                self.fetch(area, from, &mut |done, total| {
                    let wanted = watch(done, total);
                    progress(done, total) && wanted
                })
            },
            crate::jobs::tides_ended,
        )
    }
    fn import(&mut self, database: &[u8], area: Area) -> Result<TidesDownloaded, TideError> {
        let area = checked(area)?;
        let found = openwaters::stations(database, |place| inside(area, place))
            .map_err(TideError::BadRequest)?;
        let mut done = TidesDownloaded::default();
        let mut kept = Vec::new();
        for station in found {
            match station.and_then(|station| {
                harmonics(station.mean, &station.constituents)
                    .map(|_| station.clone())
                    .map_err(|why| (station.station.id.clone(), why))
            }) {
                Ok(station) => kept.push(station),
                Err(failed) => done.failed.push(failed),
            }
        }
        self.store.put(&kept)?;
        done.stations = kept.len();
        Ok(done)
    }

    fn remove(&mut self, which: &TideRemoval) -> Result<usize, TideError> {
        let ids = match which {
            TideRemoval::Id(id) => vec![id.clone()],
            TideRemoval::Area(area) => {
                let area = checked(*area)?;
                self.store
                    .stations()?
                    .into_iter()
                    .filter(|station| inside(area, station.position))
                    .map(|station| station.id)
                    .collect()
            }
        };
        match (self.store.remove(&ids)?, which) {
            (0, TideRemoval::Id(id)) => Err(TideError::NotFound(id.clone())),
            (removed, _) => Ok(removed),
        }
    }
}

impl Tides {
    /// [`TideChange::download`], without keeping it as a job.
    pub(crate) fn fetch(
        &mut self,
        area: Area,
        from: TideSource,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError> {
        let area = checked(area)?;
        let source = self.source.clone();
        if from == TideSource::OpenWaters {
            return self.fetch_database(&source, area, progress);
        }
        // Until the lists have come it is not known how many stations there are: 0 of 0.
        let listed = {
            let mut line = Line::new(
                download::agent(source.https_only),
                source.retry,
                0,
                &mut *progress,
            );
            let listed = listed(&mut line, &source, area);
            if line.stopped {
                return Ok(TidesDownloaded {
                    stopped: true,
                    ..TidesDownloaded::default()
                });
            }
            listed?
        };
        // Open Waters' database leaves NOAA's stations out, so the two do not overlap. It is asked
        // too where NOAA has no station with heights: its current stations reach Canadian waters.
        let database_too =
            from == TideSource::Automatic && listed.iter().all(|station| station.bin.is_some());
        if database_too && listed.is_empty() {
            return self.fetch_database(&source, area, progress);
        }
        if listed.len() > MOST_STATIONS {
            return Err(TideError::BadRequest(format!(
                "{} stations are there, more than {MOST_STATIONS}; ask for a smaller area",
                listed.len()
            )));
        }
        let stations = listed.len();
        let mut line = Line::new(
            download::agent(source.https_only),
            source.retry,
            stations,
            &mut *progress,
        );
        let mut done = TidesDownloaded::default();
        let mut lost = 0;
        let mut references = References::new();
        for station in listed {
            line.told(0);
            if line.stopped {
                break;
            }
            line.answer_begins();
            match fetched(&mut line, &source, &station, &mut references) {
                Ok(kept) => {
                    self.store.put(std::slice::from_ref(&kept))?;
                    done.stations += 1;
                    lost = 0;
                }
                Err(_) if line.stopped => break,
                Err(why) => {
                    lost = if why.unanswered { lost + 1 } else { 0 };
                    done.failed.push((station.id, why.why));
                }
            }
            line.told(1);
            if lost == UNANSWERED {
                done.unanswered = true;
                break;
            }
        }
        done.stopped = line.stopped;
        if database_too && !done.stopped && !done.unanswered {
            let more = self.fetch_database(&source, area, &mut |n, of| {
                progress(stations + n, stations + of)
            })?;
            done.stations += more.stations;
            done.failed.extend(more.failed);
            done.stopped = more.stopped;
        }
        Ok(done)
    }

    /// Fetches from a test's server instead, without waiting between requests.
    #[cfg(test)]
    pub(crate) fn fetching_from(&mut self, address: String) {
        self.source = Source {
            address: address.clone(),
            registry: address,
            https_only: false,
            pause: Duration::ZERO,
            retry: Duration::ZERO,
        };
    }

    /// The database's current release from the registry, and of it the stations of an area.
    fn fetch_database(
        &mut self,
        source: &Source,
        area: Area,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError> {
        let agent = download::agent(source.https_only);
        let mut line = Line::new(agent, source.retry, 2, progress);
        let stopped = TidesDownloaded {
            stopped: true,
            ..TidesDownloaded::default()
        };
        let ask = |line: &mut Line<'_>, address: &str, most| {
            line.answer_begins();
            line.get(address, most)
                .map_err(|why: Failed| TideError::Unfetched(why.to_string()))
        };
        line.told(0);
        if line.stopped {
            return Ok(stopped);
        }
        let releases = format!("{}/@slackwater/database", source.registry);
        let releases = ask(&mut line, &releases, MOST_RELEASES)?;
        let (version, address) =
            package::release(&releases, &source.registry).map_err(TideError::Unfetched)?;
        line.told(1);
        if line.stopped {
            return Ok(stopped);
        }
        let asked = format!("{},{},{},{}", area.south, area.west, area.north, area.east);
        if self.store.fetched(&asked)?.as_ref() == Some(&version) {
            line.told(1);
            return Ok(TidesDownloaded {
                current: true,
                ..TidesDownloaded::default()
            });
        }
        let bytes = match line.get_large(&address, MOST_PACKAGE, PACKAGE_WITHIN) {
            Err(Failed::Stopped) => return Ok(stopped),
            bytes => bytes.map_err(|why| TideError::Unfetched(why.to_string()))?,
        };
        let database = package::database(&bytes).map_err(TideError::Unfetched)?;
        let done = self.import(&database, area)?;
        self.store.note_fetched(&asked, &version)?;
        line.told(1);
        Ok(done)
    }
}

/// The stations of NOAA's two lists that are inside an area.
fn listed(line: &mut Line<'_>, source: &Source, area: Area) -> Result<Vec<Listed>, TideError> {
    let mut list = |kind: &str| {
        line.told(0);
        if line.stopped {
            return Err(TideError::Unfetched("stopped".to_owned()));
        }
        line.answer_begins();
        let address = format!("{}/stations.json?type={kind}&units=metric", source.address);
        let bytes = line.get(&address, MOST_LIST);
        pause(source.pause);
        bytes.map_err(|why| TideError::Unfetched(why.to_string()))
    };
    let tides = noaa::tide_stations(&list("harcon")?).map_err(TideError::Unfetched)?;
    let subordinates =
        noaa::tide_subordinates(&list("tidepredictions")?).map_err(TideError::Unfetched)?;
    let currents =
        noaa::current_stations(&list("currentpredictions")?).map_err(TideError::Unfetched)?;
    Ok(tides
        .into_iter()
        .chain(subordinates)
        .chain(currents)
        .filter(|station| inside(area, station.position))
        .collect())
}

/// Why a station is not kept.
struct Missed {
    why: String,
    /// Whether nothing, or not all of an answer, came.
    unanswered: bool,
}

impl From<String> for Missed {
    fn from(why: String) -> Self {
        Self {
            why,
            unanswered: false,
        }
    }
}

/// What predicts at a station with constants of its own.
#[derive(Debug, Clone)]
struct Predictor {
    mean: f64,
    kind: TideKind,
    constituents: Vec<Term>,
    high_water: Option<f64>,
}

/// The references already fetched, by id and depth bin: several stations often share one.
type References = HashMap<(String, Option<i64>), Predictor>;

/// The answer of one request about a station.
fn ask(line: &mut Line<'_>, source: &Source, path: &str) -> Result<Vec<u8>, Missed> {
    let bytes = line.get(&format!("{}/stations/{path}", source.address), MOST_ONE);
    pause(source.pause);
    bytes.map_err(|why| Missed {
        unanswered: matches!(
            why,
            Failed::Unreached(_) | Failed::Slow(_) | Failed::CutOff(_)
        ),
        why: why.to_string(),
    })
}

/// Whether NOAA gives constants for a current station at a depth bin.
fn has_constants(line: &mut Line<'_>, source: &Source, id: &str, bin: i64) -> Result<bool, Missed> {
    let path = format!("{id}/harcon.json?units=metric&bin={bin}");
    let answer = ask(line, source, &path)?;
    Ok(!noaa::current_constants(&answer, bin)?
        .constituents
        .is_empty())
}

/// The constants of a station and what they predict; `bin` is a current station's depth bin.
fn constants(
    line: &mut Line<'_>,
    source: &Source,
    id: &str,
    bin: Option<(i64, Option<f64>)>,
) -> Result<Predictor, Missed> {
    let (mean, kind, constants, high_water) = if let Some((bin, depth)) = bin {
        let answer = ask(
            line,
            source,
            &format!("{id}/harcon.json?units=metric&bin={bin}"),
        )?;
        let constants = noaa::current_constants(&answer, bin)?;
        let (mean, flood) = constants.flow.ok_or_else(|| "no constants".to_owned())?;
        (mean, TideKind::Stream { flood, depth }, constants, None)
    } else {
        let constants: Constants = noaa::tide_constants(&ask(
            line,
            source,
            &format!("{id}/harcon.json?units=metric"),
        )?)?;
        let (mean, high) = noaa::levels(&ask(
            line,
            source,
            &format!("{id}/datums.json?units=metric"),
        )?)?;
        (mean, TideKind::Height, constants, high)
    };
    let constituents: Vec<Term> = constants
        .constituents
        .into_iter()
        .map(|(name, amplitude, phase)| Term {
            name,
            amplitude,
            phase,
            line: None,
        })
        .collect();
    // What cannot be predicted is not kept.
    harmonics(mean, &constituents)?;
    Ok(Predictor {
        mean,
        kind,
        constituents,
        high_water,
    })
}

/// One station, checked: its constants, or its offsets and its reference's constants.
fn fetched(
    line: &mut Line<'_>,
    source: &Source,
    station: &Listed,
    references: &mut References,
) -> Result<Kept, Missed> {
    let id = &station.id;
    // NOAA predicts a station with constants of its own from them, even one its list calls
    // subordinate.
    let subordinate = match station.bin {
        Some((bin, _)) if station.subordinate => !has_constants(line, source, id, bin)?,
        _ => station.subordinate,
    };
    let (predictor, reference, offsets) = if subordinate {
        let found = if let Some((bin, _)) = station.bin {
            let answer = ask(
                line,
                source,
                &format!("{id}_{bin}/currentpredictionoffsets.json"),
            )?;
            noaa::current_offsets(&answer)?
        } else {
            let answer = ask(line, source, &format!("{id}/tidepredoffsets.json"))?;
            noaa::tide_offsets(&answer)?
        };
        let key = (found.reference.clone(), found.bin);
        let mut predictor = match references.get(&key) {
            Some(predictor) => predictor.clone(),
            None => {
                let bin = found.bin.map(|bin| (bin, None));
                let predictor = constants(line, source, &found.reference, bin)?;
                references.insert(key, predictor.clone());
                predictor
            }
        };
        // The direction and the depth are the station's own.
        if let (TideKind::Stream { .. }, Some(flood)) = (predictor.kind, found.flood) {
            let depth = station.bin.and_then(|(_, depth)| depth);
            predictor.kind = TideKind::Stream { flood, depth };
        }
        predictor.high_water = None;
        (predictor, Some(found.reference), Some(found.offsets))
    } else {
        (constants(line, source, id, station.bin)?, None, None)
    };
    let Predictor {
        mean,
        kind,
        constituents,
        high_water,
    } = predictor;
    Ok(Kept {
        station: TideStation {
            id: station.id.clone(),
            name: station.name.clone(),
            position: station.position,
            kind,
            datum: matches!(kind, TideKind::Height).then(|| "MLLW".to_owned()),
            attribution: None,
            reference,
        },
        mean,
        constituents,
        high_water,
        offsets,
    })
}
