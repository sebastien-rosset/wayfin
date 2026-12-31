//! The tide stations of a data directory (SPEC-0256): fetched from NOAA, kept, and predicted.

use std::path::Path;
use std::time::Duration;

use database::tides::{Kept, Tides as Store};
use engine_api::{
    Area, TideChange, TideError, TideKind, TidePrediction, TideRead, TideStation, TidesDownloaded,
};
use envstore::harmonic::Harmonics;

use crate::download::{self, Failed};
use crate::forecast::line::{Line, pause};
use noaa::{Constants, Listed};

pub(crate) mod noaa;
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

/// Where stations are fetched from.
#[derive(Debug, Clone)]
pub(crate) struct Source {
    /// The address of NOAA's metadata service, without a slash at the end.
    pub address: String,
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
}

impl Tides {
    pub(crate) fn open(data: &Path) -> Result<Self, TideError> {
        Store::open(data).map(|store| Self {
            store,
            source: Source::default(),
        })
    }
}

/// An area that can be asked about, or why it is not one.
fn checked(area: Area) -> Result<Area, TideError> {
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

    fn predict(&self, id: &str, times: &[i64]) -> Result<TidePrediction, TideError> {
        if times.len() > MOST_TIMES {
            return Err(TideError::BadRequest(format!(
                "more than {MOST_TIMES} times"
            )));
        }
        let kept = self
            .store
            .station(id)?
            .ok_or_else(|| TideError::NotFound(id.to_owned()))?;
        let harmonics = harmonics(kept.mean, &kept.constituents).map_err(TideError::Unreadable)?;
        Ok(TidePrediction {
            station: kept.station,
            values: times.iter().map(|&time| harmonics.at(time)).collect(),
        })
    }
}

/// The prediction of these constants, or what is wrong with them.
fn harmonics(mean: f64, constituents: &[(String, f64, f64)]) -> Result<Harmonics, String> {
    if constituents.is_empty() {
        return Err("no constants".to_owned());
    }
    let mut harmonics = Harmonics::new(mean).ok_or("a mean that is not one of a tide")?;
    for (name, amplitude, phase) in constituents {
        if !harmonics.add(name, *amplitude, *phase) {
            return Err(format!("the constituent {name} cannot be used"));
        }
    }
    Ok(harmonics)
}

impl TideChange for Tides {
    fn download(
        &mut self,
        area: Area,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError> {
        let area = checked(area)?;
        let source = self.source.clone();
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
        if listed.len() > MOST_STATIONS {
            return Err(TideError::BadRequest(format!(
                "{} stations are there, more than {MOST_STATIONS}; ask for a smaller area",
                listed.len()
            )));
        }
        let mut line = Line::new(
            download::agent(source.https_only),
            source.retry,
            listed.len(),
            progress,
        );
        let mut done = TidesDownloaded::default();
        let mut lost = 0;
        for station in listed {
            line.told(0);
            if line.stopped {
                break;
            }
            line.answer_begins();
            match fetched(&mut line, &source, &station) {
                Ok(kept) => {
                    self.store.put(&kept)?;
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
    let currents =
        noaa::current_stations(&list("currentpredictions")?).map_err(TideError::Unfetched)?;
    Ok(tides
        .into_iter()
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

/// One station's constants, checked.
fn fetched(line: &mut Line<'_>, source: &Source, station: &Listed) -> Result<Kept, Missed> {
    let mut ask = |path: String| {
        let bytes = line.get(&format!("{}/stations/{path}", source.address), MOST_ONE);
        pause(source.pause);
        bytes.map_err(|why| Missed {
            unanswered: matches!(
                why,
                Failed::Unreached(_) | Failed::Slow(_) | Failed::CutOff(_)
            ),
            why: why.to_string(),
        })
    };
    let id = &station.id;
    let (mean, kind, constants) = if let Some((bin, depth)) = station.bin {
        let answer = ask(format!("{id}/harcon.json?units=metric&bin={bin}"))?;
        let constants = noaa::current_constants(&answer, bin)?;
        let (mean, flood) = constants.flow.ok_or_else(|| "no constants".to_owned())?;
        (mean, TideKind::Stream { flood, depth }, constants)
    } else {
        let constants: Constants =
            noaa::tide_constants(&ask(format!("{id}/harcon.json?units=metric"))?)?;
        let mean = noaa::mean_level(&ask(format!("{id}/datums.json?units=metric"))?)?;
        (mean, TideKind::Height, constants)
    };
    // What cannot be predicted is not kept.
    harmonics(mean, &constants.constituents)?;
    Ok(Kept {
        station: TideStation {
            id: station.id.clone(),
            name: station.name.clone(),
            position: station.position,
            kind,
        },
        mean,
        constituents: constants.constituents,
    })
}
