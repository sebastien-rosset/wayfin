//! What a passage job downloads (SPEC-0267).

use engine_api::{Area, Distance, Download, ForecastModel, LegMethod, Passage, Position};
use geodesy::{geodesic, rhumb_line};

use super::size;

/// Nearer than this the boat is there.
const ARRIVED: f64 = 1_852.0;
/// The margin, as a share of the distance, and the least and most of it in degrees.
const MARGIN: (f64, f64, f64) = (0.15, 2.0, 10.0);
/// The time to run is taken this much longer: a boat is slower more often than faster.
const SLACK: f64 = 1.25;
/// The points of each leg that are looked at.
const POINTS: u32 = 64;
/// The longer steps a budget may bring a forecast to.
const LONGER: [u32; 2] = [6, 12];
/// A forecast is not made shorter than this many steps, which is four forecast times.
const FEWEST: u32 = 3;

/// The download for the way from `from` through each point of `way`, along the leg that ends
/// there; `None` once nothing is ahead.
pub(super) fn plan(
    from: Position,
    way: &[(Position, LegMethod)],
    passage: &Passage,
) -> Option<Download> {
    let mut start = from;
    let mut distance = 0.0;
    let mut held = Reach::new_at(from);
    for &(end, method) in way {
        distance += held.leg(start, end, method);
        start = end;
    }
    if distance < ARRIVED {
        return None;
    }
    let (hours, step) = span(distance / passage.speed / 3_600.0 * SLACK, passage.model);
    Some(Download {
        model: passage.model,
        area: held.area(distance),
        wind: passage.wind,
        waves: passage.waves,
        hours,
        step,
    })
}

/// `wanted` made small enough for `budget` bytes: first a longer step, then less far ahead; `None`
/// when it cannot be.
pub(super) fn fit(mut wanted: Download, budget: u64) -> Option<Download> {
    let over = |wanted: &Download| size::forecast(wanted) > budget;
    for step in LONGER {
        let hours = wanted.hours.next_multiple_of(step);
        if over(&wanted) && step > wanted.step && hours >= FEWEST * step {
            (wanted.hours, wanted.step) = (hours, step);
        }
    }
    while over(&wanted) && wanted.hours > FEWEST * wanted.step {
        wanted.hours -= wanted.step;
    }
    (!over(&wanted)).then_some(wanted)
}

/// The least and most latitude and longitude of the points looked at.
struct Reach {
    latitude: (f64, f64),
    /// Longitudes go on past 180, so that the least and the most are of the way taken.
    longitude: (f64, f64),
    last: f64,
}

impl Reach {
    fn new_at(from: Position) -> Self {
        let (latitude, longitude) = (from.latitude_degrees(), from.longitude_degrees());
        Self {
            latitude: (latitude, latitude),
            longitude: (longitude, longitude),
            last: longitude,
        }
    }

    /// Takes in a leg, and says how long it is in metres.
    fn leg(&mut self, from: Position, to: Position, method: LegMethod) -> f64 {
        let (distance, course) = match method {
            LegMethod::GreatCircle => {
                let way = geodesic::inverse(from, to);
                (way.distance.metres(), way.initial_azimuth)
            }
            LegMethod::Rhumb => {
                let way = rhumb_line::inverse(from, to);
                (way.distance.metres(), way.course)
            }
        };
        for point in 1..=POINTS {
            let along = Distance::from_metres(distance * f64::from(point) / f64::from(POINTS));
            let there = match method {
                LegMethod::GreatCircle => geodesic::direct(from, course, along)
                    .ok()
                    .map(|there| there.end),
                LegMethod::Rhumb => rhumb_line::direct(from, course, along).ok(),
            };
            if let Some(there) = there {
                self.take(there);
            }
        }
        // The end itself, whatever the arithmetic of the way to it made of it.
        self.take(to);
        distance
    }

    fn take(&mut self, there: Position) {
        let turn = (there.longitude_degrees() - self.last + 180.0).rem_euclid(360.0) - 180.0;
        self.last += turn;
        self.longitude = (
            self.longitude.0.min(self.last),
            self.longitude.1.max(self.last),
        );
        let north = there.latitude_degrees();
        self.latitude = (self.latitude.0.min(north), self.latitude.1.max(north));
    }

    /// The area in whole degrees, with the margin of a way of `distance` metres.
    fn area(&self, distance: f64) -> Area {
        // A degree of latitude is 60 nautical miles.
        let margin = (distance / 1_852.0 / 60.0 * MARGIN.0).clamp(MARGIN.1, MARGIN.2);
        let (west, east) = (
            (self.longitude.0 - margin).floor(),
            (self.longitude.1 + margin).ceil(),
        );
        let (west, east) = if east - west >= 360.0 {
            (-180.0, 180.0)
        } else {
            (
                (west + 180.0).rem_euclid(360.0) - 180.0,
                180.0 - (180.0 - east).rem_euclid(360.0),
            )
        };
        Area {
            south: (self.latitude.0 - margin).floor().max(-90.0),
            north: (self.latitude.1 + margin).ceil().min(90.0),
            west,
            east,
        }
    }
}

/// The hours and the step for a time to run.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn span(hours: f64, model: ForecastModel) -> (u32, u32) {
    let step = if model == ForecastModel::Aifs || hours > 144.0 {
        6
    } else {
        3
    };
    let most = if model == ForecastModel::Gfs {
        384
    } else {
        360
    };
    // A cast saturates, and the most bounds it.
    let steps = (hours / f64::from(step)).ceil().min(f64::from(most)) as u32;
    ((steps.max(4) * step).min(most), step)
}

#[cfg(test)]
mod tests {
    use engine_api::{ForecastModel, PassageEnd};

    use super::*;

    const KNOT: f64 = 1852.0 / 3600.0;

    /// The plan for a passage to a position.
    fn plan(from: Position, passage: &Passage) -> Option<Download> {
        let PassageEnd::Point(to) = passage.destination else {
            panic!("a position")
        };
        super::plan(from, &[(to, LegMethod::GreatCircle)], passage)
    }

    fn at(latitude: f64, longitude: f64) -> Position {
        Position::from_degrees(latitude, longitude).expect("a position")
    }

    fn passage(model: ForecastModel, destination: Position, knots: f64) -> Passage {
        Passage {
            model,
            destination: PassageEnd::Point(destination),
            speed: knots * KNOT,
            wind: true,
            waves: false,
        }
    }

    // SPEC-0267, criterion 1
    #[test]
    fn the_area_holds_the_great_circle_and_a_margin() {
        // Due east along 45 north, the great circle reaches further north than both ends.
        let got = plan(
            at(45.0, -60.0),
            &passage(ForecastModel::Gfs, at(45.0, -10.0), 6.0),
        )
        .expect("a download")
        .area;
        // About 2100 nautical miles: a margin of 5 and a quarter degrees.
        assert_eq!((got.west, got.east), (-66.0, -4.0));
        assert_eq!(got.south, 39.0);
        assert!(got.north >= 53.0 && got.north <= 55.0, "{}", got.north);
        // A short hop keeps 2 degrees.
        let near = plan(
            at(48.0, -123.0),
            &passage(ForecastModel::Gfs, at(48.5, -123.0), 6.0),
        )
        .expect("a download")
        .area;
        assert_eq!(
            (near.south, near.north, near.west, near.east),
            (46.0, 51.0, -125.0, -121.0)
        );
    }

    // SPEC-0267, criterion 1
    #[test]
    fn the_area_crosses_180() {
        let got = plan(
            at(-18.0, 178.0),
            &passage(ForecastModel::Gfs, at(-18.0, -178.0), 6.0),
        )
        .expect("a download")
        .area;
        assert_eq!((got.west, got.east), (176.0, -176.0));
    }

    // SPEC-0267, criterion 2
    #[test]
    fn the_hours_cover_the_time_to_run_and_a_quarter() {
        // One degree of latitude is about 60 nautical miles.
        let asked = |model, degrees: f64, knots| {
            let got =
                plan(at(0.0, 0.0), &passage(model, at(degrees, 0.0), knots)).expect("a download");
            (got.hours, got.step)
        };
        // 600 miles at 6 knots: 100 h, and a quarter is 125.
        assert_eq!(asked(ForecastModel::Gfs, 10.05, 6.0), (126, 3));
        assert_eq!(asked(ForecastModel::Aifs, 10.05, 6.0), (126, 6));
        // At 3 knots 251 h.
        assert_eq!(asked(ForecastModel::Ifs, 10.05, 3.0), (252, 6));
        // At least four steps, at most what the source has.
        assert_eq!(asked(ForecastModel::Gfs, 0.1, 6.0), (12, 3));
        assert_eq!(asked(ForecastModel::Ifs, 60.0, 1.0), (360, 6));
        assert_eq!(asked(ForecastModel::Gfs, 60.0, 1.0), (384, 6));
    }
}

#[cfg(test)]
mod edges {
    use engine_api::{ForecastModel, PassageEnd};

    use super::*;

    fn at(latitude: f64, longitude: f64) -> Position {
        Position::from_degrees(latitude, longitude).expect("a position")
    }

    /// The plan for a passage to a position.
    fn plan(from: Position, passage: &Passage) -> Option<Download> {
        let PassageEnd::Point(to) = passage.destination else {
            panic!("a position")
        };
        super::plan(from, &[(to, LegMethod::GreatCircle)], passage)
    }

    fn to(destination: Position) -> Passage {
        Passage {
            model: ForecastModel::Gfs,
            destination: PassageEnd::Point(destination),
            speed: 3.0,
            wind: true,
            waves: false,
        }
    }

    // SPEC-0267, criterion 3
    #[test]
    fn within_a_mile_there_is_nothing_to_get() {
        assert_eq!(plan(at(0.0, 0.0), &to(at(0.0, 0.01))), None);
        assert!(plan(at(0.0, 0.0), &to(at(0.0, 0.02))).is_some());
    }

    // SPEC-0267, criterion 1
    #[test]
    fn the_way_west_across_180_and_the_far_south_are_held() {
        let got = plan(at(-18.0, -178.0), &to(at(-18.0, 178.0)))
            .expect("a download")
            .area;
        assert_eq!((got.west, got.east), (176.0, -176.0));
        // Along a meridian, the middle of the way is part of it: the area is that of the ends.
        let got = plan(at(-30.0, 10.0), &to(at(-40.0, 10.0)))
            .expect("a download")
            .area;
        assert_eq!((got.south, got.north), (-42.0, -28.0));
        assert_eq!((got.west, got.east), (8.0, 12.0));
    }
}

#[cfg(test)]
mod course {
    use engine_api::{ForecastModel, PassageEnd};

    use super::*;

    fn at(latitude: f64, longitude: f64) -> Position {
        Position::from_degrees(latitude, longitude).expect("a position")
    }

    const PASSAGE: Passage = Passage {
        model: ForecastModel::Gfs,
        destination: PassageEnd::ActiveCourse,
        speed: 6.0 * 1852.0 / 3600.0,
        wind: true,
        waves: true,
    };

    fn rhumb(positions: &[(f64, f64)]) -> Vec<(Position, LegMethod)> {
        positions
            .iter()
            .map(|&(latitude, longitude)| (at(latitude, longitude), LegMethod::Rhumb))
            .collect()
    }

    // SPEC-0280, criterion 1
    #[test]
    fn the_area_holds_every_leg_still_ahead() {
        // East along the equator, then north: 1200 nautical miles, so a margin of just under 3
        // degrees, which the direct line to the last point would not reach.
        let got =
            plan(at(0.0, 0.0), &rhumb(&[(0.0, 10.0), (10.0, 10.0)]), &PASSAGE).expect("a download");
        let area = got.area;
        assert_eq!(
            (area.south, area.north, area.west, area.east),
            (-3.0, 13.0, -3.0, 13.0)
        );
        // 200 hours and a quarter.
        assert_eq!((got.hours, got.step), (252, 6));
    }

    // SPEC-0280, criterion 1
    #[test]
    fn a_leg_is_followed_along_its_path() {
        let north = |method| {
            plan(at(50.0, -60.0), &[(at(50.0, -10.0), method)], &PASSAGE)
                .expect("a download")
                .area
                .north
        };
        assert!(north(LegMethod::GreatCircle) >= north(LegMethod::Rhumb) + 2.0);
    }

    // SPEC-0280, criterion 1
    #[test]
    fn legs_across_180_are_one_area() {
        let got = plan(
            at(0.0, 176.0),
            &rhumb(&[(0.0, 179.0), (0.0, -176.0)]),
            &PASSAGE,
        )
        .expect("a download")
        .area;
        assert_eq!((got.west, got.east), (174.0, -174.0));
    }

    // SPEC-0280, criterion 2
    #[test]
    fn with_nothing_ahead_there_is_nothing_to_get() {
        assert_eq!(plan(at(0.0, 0.0), &[], &PASSAGE), None);
    }

    fn wanted(hours: u32) -> Download {
        Download {
            model: ForecastModel::Gfs,
            area: Area {
                south: 0.0,
                north: 10.0,
                west: 0.0,
                east: 10.0,
            },
            wind: true,
            waves: true,
            hours,
            step: 3,
        }
    }

    // SPEC-0280, criterion 5
    #[test]
    fn a_passage_over_the_budget_takes_longer_steps_then_reaches_less_far() {
        // About 1,900 kB as asked, 980 kB every 6 hours and 510 kB every 12.
        let got = |budget| fit(wanted(120), budget).map(|got| (got.hours, got.step));
        assert_eq!(got(2_100_000), Some((120, 3)));
        assert_eq!(got(1_150_000), Some((120, 6)));
        assert_eq!(got(575_000), Some((120, 12)));
        assert_eq!(got(305_000), Some((60, 12)));
        assert_eq!(got(191_000), Some((36, 12)));
        // Four forecast times are the fewest.
        assert_eq!(got(171_000), None);
        // A short passage keeps its step rather than end with fewer times.
        let short = fit(wanted(12), 171_000).map(|got| (got.hours, got.step));
        assert_eq!(short, None);
    }
}
