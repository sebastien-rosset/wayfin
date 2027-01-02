//! The tide stations of a data directory as the route check reads them (SPEC-0283).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use database::tides::{HeightStation, Tides as Store};
use engine_api::{ChartQueryError, TideError};
use envstore::harmonic::Harmonics;
use route::water::{Station, Tides};

use crate::tides::harmonics;

#[cfg(test)]
mod tests;

/// How often within the time of a leg the height is looked at.
const STEP: i64 = 600_000;

/// The longest time that is looked through; a longer one takes what the constants can ever give.
const LONGEST: i64 = 48 * 3_600_000;

/// A station and the time asked about.
type Asked = (usize, Option<(i64, i64)>);

/// The stations, each read when it is first asked about.
pub(crate) struct Sea {
    store: Store,
    stations: Vec<Station>,
    read: RefCell<HashMap<usize, Option<Harmonics>>>,
    /// What was answered: every piece of a leg asks again.
    ranges: RefCell<HashMap<Asked, (f64, f64)>>,
    /// The first station that could not be read; the check that met it is refused.
    failed: RefCell<Option<String>>,
}

fn unreadable(error: TideError) -> ChartQueryError {
    ChartQueryError::Unreadable(error.to_string())
}

/// The `VERDAT` code of a datum that tide credit is given from.
fn code(datum: Option<&str>) -> Option<u8> {
    match datum? {
        "MLLW" => Some(12),
        "LAT" => Some(23),
        _ => None,
    }
}

impl Sea {
    /// `None` where the directory keeps no height station.
    pub(crate) fn open(data: &Path) -> Result<Option<Self>, ChartQueryError> {
        let store = Store::open(data).map_err(unreadable)?;
        let stations: Vec<_> = store
            .heights()
            .map_err(unreadable)?
            .into_iter()
            .map(
                |HeightStation {
                     station,
                     mean,
                     high_water,
                 }| Station {
                    position: station.position,
                    datum: code(station.datum.as_deref()),
                    id: station.id,
                    high_water,
                    mean,
                },
            )
            .collect();
        Ok((!stations.is_empty()).then(|| Self {
            store,
            stations,
            read: RefCell::default(),
            ranges: RefCell::default(),
            failed: RefCell::default(),
        }))
    }

    /// The error of a station that could not be read since the stations were opened.
    pub(crate) fn whole(&self) -> Result<(), ChartQueryError> {
        match self.failed.borrow().as_ref() {
            Some(why) => Err(ChartQueryError::Unreadable(why.clone())),
            None => Ok(()),
        }
    }

    fn load(&self, id: &str) -> Result<Harmonics, String> {
        let kept = self.store.station(id).map_err(|error| error.to_string())?;
        let kept = kept.ok_or_else(|| format!("the tide station {id} is gone"))?;
        harmonics(kept.mean, &kept.constituents)
    }
}

impl Tides for Sea {
    fn stations(&self) -> &[Station] {
        &self.stations
    }

    fn range(&self, station: usize, window: Option<(i64, i64)>) -> (f64, f64) {
        let window = window.filter(|(from, to)| to - from <= LONGEST);
        if let Some(&range) = self.ranges.borrow().get(&(station, window)) {
            return range;
        }
        let range = self.worked_out(station, window);
        self.ranges.borrow_mut().insert((station, window), range);
        range
    }
}

impl Sea {
    fn worked_out(&self, station: usize, window: Option<(i64, i64)>) -> (f64, f64) {
        let mut read = self.read.borrow_mut();
        let harmonics = read.entry(station).or_insert_with(|| {
            let id = self.stations.get(station).map_or("", |s| s.id.as_str());
            self.load(id)
                .map_err(|why| {
                    self.failed.borrow_mut().get_or_insert(why);
                })
                .ok()
        });
        // A station that cannot be read refuses the whole check, so what is given here is unused.
        let Some(harmonics) = harmonics else {
            return (0.0, 0.0);
        };
        match window {
            Some((from, to)) => {
                let steps = (to - from).max(0) / STEP;
                (0..=steps)
                    .map(|step| from + step * STEP)
                    .chain([to])
                    .map(|time| harmonics.at(time))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), height| {
                        (low.min(height), high.max(height))
                    })
            }
            None => harmonics.bounds(),
        }
    }
}
