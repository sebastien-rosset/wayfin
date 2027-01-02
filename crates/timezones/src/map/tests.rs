//! SPEC-0317, criteria 1 to 9, on a made-up world with exact borders.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use jiff::tz::{Offset, TimeZone};

use super::*;
use crate::Area;

/// Land A (UTC+1) from 0 to 10 east, land B (UTC+2) from 10 to 20, land C (UTC+1) north of A, all
/// 10 degrees high; land D (central European time, with summer time) from 30 to 40 east; a
/// nautical zone of UTC-3 drawn from 40 to 30 west. The rest is nautical by longitude.
fn world(step: f64) -> ZoneFile {
    let fixed = |hours: i8| TimeZone::fixed(Offset::from_hours(hours).unwrap());
    let summer = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    let mut file = ZoneFile::default();
    let mut add = |name: &str, rules: TimeZone, squares: &[[f64; 4]]| {
        file.zones.insert(name.to_owned(), file.rules.len());
        file.rules.push(rules);
        let zone = file.names.len();
        file.names.push(name.to_owned());
        for &[west, south, east, north] in squares {
            file.areas
                .push(square(zone, [west, south, east, north], step));
        }
    };
    add("Land/A", fixed(1), &[[0.0, 0.0, 10.0, 10.0]]);
    add("Land/B", fixed(2), &[[10.0, 0.0, 20.0, 10.0]]);
    add("Land/C", fixed(1), &[[0.0, 10.0, 10.0, 20.0]]);
    add("Land/D", summer, &[[30.0, 0.0, 40.0, 10.0]]);
    add("Etc/GMT+3", fixed(-3), &[[-40.0, 0.0, -30.0, 10.0]]);
    for (name, hours) in [
        ("Etc/GMT", 0),
        ("Etc/GMT-1", 1),
        ("Etc/GMT-2", 2),
        ("Etc/GMT-3", 3),
        ("Etc/GMT+1", -1),
        ("Etc/GMT-12", 12),
        ("Etc/GMT+12", -12),
    ] {
        add(name, fixed(hours), &[]);
    }
    file
}

/// The outline of a square, a point every `step` degrees, not closed.
fn square(zone: usize, [west, south, east, north]: [f64; 4], step: f64) -> Area {
    let scaled = |value: f64| (value * SCALE).round() as i64;
    let corners = [(west, south), (east, south), (east, north), (west, north)];
    let mut ring = Vec::new();
    for (index, &(x, y)) in corners.iter().enumerate() {
        let (to_x, to_y) = corners[(index + 1) % 4];
        let points = ((to_x - x).hypot(to_y - y) / step).ceil().max(1.0) as u32;
        for point in 0..points {
            let share = f64::from(point) / f64::from(points);
            ring.push((
                scaled(x + (to_x - x) * share),
                scaled(y + (to_y - y) * share),
            ));
        }
    }
    Area {
        zone,
        rings: vec![ring],
        west: scaled(west),
        east: scaled(east),
        south: scaled(south),
        north: scaled(north),
    }
}

fn bounds(south: f64, north: f64, west: f64, east: f64) -> Bounds {
    Bounds {
        south,
        north,
        west,
        east,
    }
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn length(lines: &[Vec<Position>]) -> f64 {
    lines
        .iter()
        .flat_map(|line| line.windows(2))
        .map(|pair| {
            (pair[1].longitude_degrees() - pair[0].longitude_degrees())
                .hypot(pair[1].latitude_degrees() - pair[0].latitude_degrees())
        })
        .sum()
}

fn near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

#[test]
fn a_line_is_where_the_offset_differs_and_nowhere_else() {
    // Corners only, and far more points than the map can show.
    for step in [10.0, 0.003] {
        let found = world(step).map(&bounds(-1.0, 21.0, -1.0, 21.0), 0).unwrap();
        // Of A: its west, its south as far as the sea keeps another time, and its east. All four
        // sides of B. Of C: its west, and its north as far as the sea differs.
        let expected = (10.0 + 7.5 + 10.0) + 40.0 + (10.0 + 7.5);
        let total = length(&found.lines);
        assert!(near(total, expected, 0.7), "{step}: {total}");
        for point in found.lines.iter().flatten() {
            let (x, y) = (point.longitude_degrees(), point.latitude_degrees());
            let on = |value: f64, border: f64| near(value, border, 0.001);
            assert!(
                on(x, 0.0)
                    || on(x, 10.0)
                    || on(x, 20.0)
                    || on(y, 0.0)
                    || on(y, 10.0)
                    || on(y, 20.0),
                "{x} {y}"
            );
        }
        assert!(found.sea.is_empty(), "no nautical polygon is there");
    }
}

#[test]
fn only_what_meets_the_bounds_is_given() {
    let file = world(1.0);
    let found = file.map(&bounds(4.0, 6.0, -1.0, 1.0), 0).unwrap();
    assert!(!found.lines.is_empty());
    for point in found.lines.iter().flatten() {
        assert!(near(point.longitude_degrees(), 0.0, 0.001), "{point:?}");
        assert!((2.9..7.1).contains(&point.latitude_degrees()), "{point:?}");
    }
    assert!(
        file.map(&bounds(40.0, 50.0, 0.0, 10.0), 0)
            .unwrap()
            .lines
            .is_empty()
    );
}

#[test]
fn nautical_polygons_are_the_sea_and_an_islet_is_left_out() {
    let mut file = world(1.0);
    let found = file.map(&bounds(-1.0, 11.0, -41.0, -29.0), 0).unwrap();
    assert_eq!(found.sea.len(), 1);
    assert_eq!(found.sea[0].len(), 1);
    let ring = &found.sea[0][0];
    assert_eq!(ring.first(), ring.last());
    assert!(
        ring.iter()
            .all(|p| (-40.001..-29.999).contains(&p.longitude_degrees()))
    );
    // A square much smaller than a cell of this map.
    file.areas
        .push(square(0, [-20.0, 0.0, -19.9999, 0.0001], 1.0));
    let found = file.map(&bounds(-10.0, 80.0, -180.0, 180.0), 0).unwrap();
    assert!(
        found
            .lines
            .iter()
            .flatten()
            .all(|p| !near(p.longitude_degrees(), -20.0, 0.01))
    );
}

#[test]
fn a_map_across_the_meridian_has_both_sides() {
    let mut file = world(1.0);
    let zone = file.names.iter().position(|n| n == "Land/B").unwrap();
    file.areas.push(square(zone, [175.0, 0.0, 178.0, 5.0], 1.0));
    file.areas
        .push(square(zone, [-178.0, 0.0, -175.0, 5.0], 1.0));
    let found = file.map(&bounds(-1.0, 6.0, 170.0, -170.0), 0).unwrap();
    let on = |x: f64| {
        found
            .lines
            .iter()
            .flatten()
            .any(|p| near(p.longitude_degrees(), x, 0.001))
    };
    assert!(on(175.0) && on(-175.0));
    let offsets: Vec<i32> = found.labels.iter().map(|label| label.offset).collect();
    assert!(
        offsets.contains(&43_200) && offsets.contains(&-43_200),
        "{offsets:?}"
    );
}

#[test]
fn bounds_that_are_no_part_of_the_world_are_refused() {
    let file = world(1.0);
    for bad in [
        bounds(-91.0, 0.0, 0.0, 1.0),
        bounds(0.0, 91.0, 0.0, 1.0),
        bounds(2.0, 1.0, 0.0, 1.0),
        bounds(0.0, 1.0, -181.0, 1.0),
        bounds(0.0, 1.0, 0.0, 181.0),
        bounds(f64::NAN, 1.0, 0.0, 1.0),
    ] {
        assert_eq!(file.map(&bad, 0), Err(MapError::Bounds), "{bad:?}");
    }
    for good in [
        bounds(-90.0, 90.0, -180.0, 180.0),
        bounds(1.0, 1.0, 5.0, 5.0),
    ] {
        assert!(file.map(&good, 0).is_ok(), "{good:?}");
    }
}

#[test]
fn each_part_with_one_offset_has_a_label_at_its_middle() {
    let file = world(1.0);
    // Inside A alone: one label, at the middle place of 24 by 16.
    let found = file.map(&bounds(1.0, 9.0, 1.0, 9.0), 0).unwrap();
    assert_eq!(found.labels.len(), 1);
    let label = &found.labels[0];
    assert_eq!(
        (label.zone.as_str(), label.offset, label.sea),
        ("Land/A", 3600, false)
    );
    assert!(near(
        label.at.longitude_degrees(),
        1.0 + 8.0 * 11.5 / 24.0,
        1e-9
    ));
    assert!(near(
        label.at.latitude_degrees(),
        1.0 + 8.0 * 7.5 / 16.0,
        1e-9
    ));
    // Half A and half B.
    let found = file.map(&bounds(1.0, 9.0, 6.0, 14.0), 0).unwrap();
    let places: Vec<(i32, f64)> = found
        .labels
        .iter()
        .map(|l| (l.offset, l.at.longitude_degrees()))
        .collect();
    assert_eq!(places.len(), 2, "{places:?}");
    assert_eq!((places[0].0, places[1].0), (3600, 7200));
    assert!(
        near(places[0].1, 6.0 + 8.0 * 5.5 / 24.0, 1e-9),
        "{places:?}"
    );
    assert!(
        near(places[1].1, 6.0 + 8.0 * 17.5 / 24.0, 1e-9),
        "{places:?}"
    );
    // The sea differs from land of the same offset.
    let found = file.map(&bounds(-9.0, 9.0, 8.0, 10.0), 0).unwrap();
    let kinds: Vec<(i32, bool)> = found.labels.iter().map(|l| (l.offset, l.sea)).collect();
    assert_eq!(kinds, [(3600, true), (3600, false)]);
}

#[test]
fn parts_are_the_places_that_are_alike_and_touch() {
    let grid = [
        1, 1, 2, //
        2, 1, 2, //
        1, 2, 2,
    ];
    assert_eq!(
        parts(&grid, 3),
        [vec![0, 1, 4], vec![2, 5, 7, 8], vec![3], vec![6]]
    );
    assert_eq!(middle(&[0, 1, 2], 3), Some(1));
    assert_eq!(middle(&[0, 3, 6, 7, 8], 3), Some(3));
    assert_eq!(middle(&[2, 5, 7, 8], 3), Some(5));
    assert_eq!(middle(&[], 3), None);
}

#[test]
fn an_outline_keeps_a_point_for_each_cell_and_the_last() {
    let ring = [
        (0.1, 0.1),
        (0.2, 0.2),
        (1.1, 0.1),
        (1.2, 0.9),
        (1.2, 1.5),
        (0.1, 0.1),
    ];
    assert_eq!(thinned(&ring, 1.0), [0, 2, 4, 5]);
    assert_eq!(thinned(&ring[..4], 1.0), [0, 2, 3]);
    assert_eq!(thinned(&[], 1.0), Vec::<usize>::new());
}

#[test]
fn a_route_is_told_each_country_with_another_offset() {
    let file = world(1.0);
    let route = [at(5.0, -5.0), at(5.0, 5.0), at(5.0, 25.0)];
    let departure = 1_800_000_000_000;
    let found = file.crossings(&route, departure, 5.0).unwrap();
    let told: Vec<(&str, i32, i32)> = found
        .iter()
        .map(|c| (c.zone.as_str(), c.before, c.after))
        .collect();
    // Back at sea after B, nothing is told.
    assert_eq!(told, [("Land/A", 0, 3600), ("Land/B", 3600, 7200)]);
    for (crossing, border) in found.iter().zip([0.0, 10.0]) {
        let x = crossing.at.longitude_degrees();
        assert!(near(x, border, 0.001), "{x}");
        let sailed = rhumb_line::inverse(route[0], crossing.at).distance.metres();
        let expected = departure + (sailed / 5.0 * 1000.0) as i64;
        assert!(
            (crossing.time - expected).abs() <= 5,
            "{} {expected}",
            crossing.time
        );
    }
    // Leaving from a country of that offset, and going to one with the same: nothing.
    assert_eq!(
        file.crossings(&[at(5.0, 5.0), at(15.0, 5.0)], 0, 5.0),
        Ok(Vec::new())
    );
    // Leaving from A, only B is told.
    let found = file
        .crossings(&[at(5.0, 5.0), at(5.0, 15.0)], 0, 5.0)
        .unwrap();
    assert_eq!(found.len(), 1);
}

#[test]
fn a_country_with_the_same_offset_is_the_one_that_counts_from_there() {
    let file = world(1.0);
    // 2027-03-28T00:00:00Z, an hour before summer time begins. From C (UTC+1) to D, which has the
    // same offset when entered and another an hour later.
    let departure = 1_806_192_000_000;
    let route = [at(5.0, 29.99), at(5.0, 30.5)];
    let mut file_c = file;
    let c = file_c.names.iter().position(|n| n == "Land/C").unwrap();
    file_c.areas.push(square(c, [29.0, 0.0, 30.0, 10.0], 1.0));
    // 56 km at 8 m/s takes two hours, over the change.
    assert_eq!(file_c.crossings(&route, departure, 8.0), Ok(Vec::new()));
}

#[test]
fn a_speed_or_a_route_that_cannot_be_sailed_is_refused() {
    let file = world(1.0);
    let route = [at(0.0, 0.0), at(0.0, 179.0)];
    for speed in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(file.crossings(&route, 0, speed), Err(MapError::Speed));
    }
    assert_eq!(
        file.crossings(&route[..1], 0, 1.0),
        Err(MapError::ShortRoute)
    );
    assert_eq!(file.crossings(&[], 0, 1.0), Err(MapError::ShortRoute));
    let there_and_back = [route[0], route[1], route[0]];
    assert!(file.crossings(&there_and_back, 0, 100.0).is_ok());
    let and_again = [route[0], route[1], route[0], route[1]];
    assert_eq!(
        file.crossings(&and_again, 0, 100.0),
        Err(MapError::LongRoute)
    );
    assert_eq!(file.crossings(&route, 0, 1e-300), Err(MapError::Calendar));
}

#[test]
fn the_next_change_of_an_offset() {
    let file = world(1.0);
    // 2027-01-15T12:00:00Z; summer time begins 2027-03-28T01:00:00Z.
    assert_eq!(
        file.next_change("Land/D", 1_800_014_400),
        Some((1_806_195_600, 7200))
    );
    assert_eq!(file.next_change("Land/A", 1_800_014_400), None);
    assert_eq!(file.next_change("Land/E", 1_800_014_400), None);
}

mod turned;
