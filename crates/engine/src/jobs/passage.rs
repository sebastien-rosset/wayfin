//! What a passage job downloads (SPEC-0267).

use engine_api::{Angle, Area, Distance, Download, ForecastModel, Passage, Position};
use geodesy::geodesic;

/// Nearer than this the boat is there.
const ARRIVED: f64 = 1_852.0;
/// The margin, as a share of the distance, and the least and most of it in degrees.
const MARGIN: (f64, f64, f64) = (0.15, 2.0, 10.0);
/// The time to run is taken this much longer: a boat is slower more often than faster.
const SLACK: f64 = 1.25;
/// The points of the great circle that are looked at.
const POINTS: u32 = 64;

/// The download for the way from `from`; `None` once the boat is there.
pub(super) fn plan(from: Position, passage: &Passage) -> Option<Download> {
    let way = geodesic::inverse(from, passage.destination);
    let distance = way.distance.metres();
    if distance < ARRIVED {
        return None;
    }
    let (hours, step) = span(distance / passage.speed / 3_600.0 * SLACK, passage.model);
    Some(Download {
        model: passage.model,
        area: area(from, way.initial_azimuth, distance),
        wind: passage.wind,
        waves: passage.waves,
        hours,
        step,
    })
}

fn area(from: Position, azimuth: Angle, distance: f64) -> Area {
    let mut latitude = (from.latitude_degrees(), from.latitude_degrees());
    // Longitudes go on past 180, so that the least and the most are of the way taken.
    let mut last = from.longitude_degrees();
    let mut longitude = (last, last);
    for point in 1..=POINTS {
        let along = Distance::from_metres(distance * f64::from(point) / f64::from(POINTS));
        let Ok(there) = geodesic::direct(from, azimuth, along) else {
            continue;
        };
        let turn = (there.end.longitude_degrees() - last + 180.0).rem_euclid(360.0) - 180.0;
        last += turn;
        longitude = (longitude.0.min(last), longitude.1.max(last));
        let north = there.end.latitude_degrees();
        latitude = (latitude.0.min(north), latitude.1.max(north));
    }
    // A degree of latitude is 60 nautical miles.
    let margin = (distance / 1_852.0 / 60.0 * MARGIN.0).clamp(MARGIN.1, MARGIN.2);
    let (west, east) = (
        (longitude.0 - margin).floor(),
        (longitude.1 + margin).ceil(),
    );
    // The shorter way spans half the world in longitude at most, so the ends never meet.
    let (west, east) = (
        (west + 180.0).rem_euclid(360.0) - 180.0,
        180.0 - (180.0 - east).rem_euclid(360.0),
    );
    Area {
        south: (latitude.0 - margin).floor().max(-90.0),
        north: (latitude.1 + margin).ceil().min(90.0),
        west,
        east,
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
        assert_eq!((got.west, got.east), (173.0, -173.0));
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
        // About 636 kB as asked, 326 kB every 6 hours and 171 kB every 12.
        let got = |budget| fit(wanted(120), budget).map(|got| (got.hours, got.step));
        assert_eq!(got(700_000), Some((120, 3)));
        assert_eq!(got(400_000), Some((120, 6)));
        assert_eq!(got(200_000), Some((120, 12)));
        assert_eq!(got(100_000), Some((60, 12)));
        assert_eq!(got(63_000), Some((36, 12)));
        // Four forecast times are the fewest.
        assert_eq!(got(60_000), None);
        // A short passage keeps its step rather than end with fewer times.
        let short = fit(wanted(12), 60_000).map(|got| (got.hours, got.step));
        assert_eq!(short, None);
    }
}
