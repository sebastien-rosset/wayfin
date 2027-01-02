//! The predicted water along a leg (SPEC-0283). Pure: the stations and their heights come from
//! [`Tides`].

use chart::pieces::Point;
use chart::plane::{Plane, Xy, point_to_edge};
use engine_api::LegWater;
use geodesy::Position;

/// How near a station has to be to a piece of a leg to say something of it: 10 NM.
const NEAR: f64 = 18_520.0;

/// A tide station that a check may use.
#[derive(Debug, Clone)]
pub struct Station {
    /// Its id.
    pub id: String,
    /// Where it is.
    pub position: Position,
    /// The datum of its heights, as a `VERDAT` code; `None` where it is not one that gives credit.
    pub datum: Option<u8>,
    /// Mean high water above that datum, m.
    pub high_water: Option<f64>,
    /// Mean sea level above that datum, m.
    pub mean: f64,
}

/// The stations and what they predict.
pub trait Tides {
    /// The height stations.
    fn stations(&self) -> &[Station];

    /// The lowest and highest heights above its datum of the station at `station` of
    /// [`Tides::stations`], m, from the first time to the last (milliseconds since 1970), or
    /// that its constants can ever give.
    fn range(&self, station: usize, window: Option<(i64, i64)>) -> (f64, f64);
}

/// What the water of a piece of a leg is, from the stations near it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Water {
    /// The lowest height of the stations near.
    pub(crate) level: f64,
    /// The lowest that the water of any of them falls from its mean sea level, m.
    pub(crate) above_mean: f64,
    /// Their datum, where all of them state the same.
    pub(crate) datum: Option<u8>,
    /// The most that the water rises above the datum, never below nothing.
    pub(crate) rise: f64,
    /// The most that it rises above mean high water, where a station states it.
    pub(crate) rise_above_high_water: f64,
}

/// The water of the piece from `from` to `to`, and what it adds to what its leg is told; `None`
/// where no station is near.
pub(crate) fn at(
    tides: &dyn Tides,
    window: Option<(i64, i64)>,
    from: Position,
    to: Position,
    told: &mut Option<LegWater>,
) -> Option<Water> {
    let plane = Plane::at(from);
    let a = Xy { x: 0.0, y: 0.0 };
    let b = plane.xy(Point::new(to));
    let mut found: Option<Water> = None;
    for (index, station) in tides.stations().iter().enumerate() {
        // A degree of latitude is far more than the distance, so no near station is left out.
        if (station.position.latitude_degrees() - from.latitude_degrees()).abs() > 1.0
            || point_to_edge(plane.xy(Point::new(station.position)), a, b) > NEAR
        {
            continue;
        }
        let (lowest, highest) = tides.range(index, window);
        let rise = highest.max(0.0);
        let above = station
            .high_water
            .map_or(rise, |high| (highest - high).max(0.0));
        let above_mean = lowest - station.mean;
        let water = found.get_or_insert(Water {
            level: lowest,
            above_mean,
            datum: station.datum,
            rise,
            rise_above_high_water: above,
        });
        water.level = water.level.min(lowest);
        water.above_mean = water.above_mean.min(above_mean);
        water.datum = water.datum.filter(|&datum| station.datum == Some(datum));
        water.rise = water.rise.max(rise);
        water.rise_above_high_water = water.rise_above_high_water.max(above);

        let leg = told.get_or_insert_with(|| LegWater {
            lowest,
            highest,
            lowest_from_mean: above_mean,
            stations: Vec::new(),
        });
        leg.lowest = leg.lowest.min(lowest);
        leg.highest = leg.highest.max(highest);
        leg.lowest_from_mean = leg.lowest_from_mean.min(above_mean);
        if !leg.stations.contains(&station.id) {
            leg.stations.push(station.id.clone());
        }
    }
    found
}
