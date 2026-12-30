//! Tests for SPEC-0172 (line simplification).

use engine_api::LegMethod;
use geodesy::{Leg, LegKind, Position, geodesic, rhumb_line};
use proptest::prelude::*;

use std::f64::consts::{PI, TAU};

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn point(latitude: f64, longitude: f64) -> Point {
    Point {
        position: at(latitude, longitude),
        time: None,
    }
}

/// Points by metres north and east of a place at 40° N.
fn metres(offsets: &[(f64, f64)]) -> Vec<Point> {
    offsets
        .iter()
        .map(|&(north, east)| point(40.0 + north / 111_035.0, -70.0 + east / 85_394.0))
        .collect()
}

fn track(points: &[Point]) -> Line<'_> {
    Line { points, legs: None }
}

fn all(_: usize, _: usize) -> bool {
    true
}

fn plain(points: &[Point], tolerance: f64) -> Vec<usize> {
    simplify(&track(points), tolerance, &[], &[], &mut all)
}

fn ranked(values: &[f64], tolerance: f64) -> Vec<usize> {
    (0..values.len())
        .filter(|&i| values[i] > tolerance)
        .collect()
}

fn method(line: &Line<'_>, i: usize) -> LegMethod {
    line.legs
        .and_then(|legs| legs.get(i).copied())
        .unwrap_or_default()
}

fn leg(line: &Line<'_>, from: usize, to: usize) -> Leg {
    let kind = match line.legs {
        Some(_) if method(line, from) == LegMethod::Rhumb => LegKind::RhumbLine,
        _ => LegKind::Geodesic,
    };
    Leg::new(kind, line.points[from].position, line.points[to].position)
}

/// A place a part of the way along the leg from `from` to the next point: straight in latitude
/// and longitude for a track, along its rhumb line or great circle for a route.
fn along(line: &Line<'_>, from: usize, to: usize, part: f64) -> Position {
    let (a, b) = (line.points[from].position, line.points[to].position);
    if line.legs.is_none() {
        let east = b.longitude_degrees() - a.longitude_degrees();
        let east = east - 360.0 * (east / 360.0).round();
        return at(
            a.latitude_degrees() + (b.latitude_degrees() - a.latitude_degrees()) * part,
            a.longitude_degrees() + east * part,
        );
    }
    let leg = leg(line, from, to);
    let distance = geodesy::Distance::from_metres(leg.length().metres() * part);
    match leg.kind() {
        LegKind::Geodesic => {
            let course = geodesic::inverse(a, b).initial_azimuth;
            geodesic::direct(a, course, distance).expect("direct").end
        }
        LegKind::RhumbLine => {
            let course = rhumb_line::inverse(a, b).course;
            rhumb_line::direct(a, course, distance).expect("direct")
        }
    }
}

/// The distance on the ellipsoid from a place to the new leg from `from` to `to`.
fn distance(line: &Line<'_>, from: usize, to: usize, place: Position) -> f64 {
    if line.legs.is_some() {
        return leg(line, from, to).distance_to(place).distance.metres();
    }
    let away = |part| {
        geodesic::inverse(place, along(line, from, to, part))
            .distance
            .metres()
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let third = (high - low) / 3.0;
        if away(low + third) < away(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    away(low).min(away(0.0)).min(away(1.0))
}

/// The farthest that a place of the line is from the leg of the result that replaces it, at the
/// points and at places along the legs.
fn error(line: &Line<'_>, kept: &[usize]) -> f64 {
    let mut worst: f64 = 0.0;
    for pair in kept.windows(2) {
        for i in pair[0]..pair[1] {
            for step in 0..=20 {
                let place = along(line, i, i + 1, f64::from(step) / 20.0);
                worst = worst.max(distance(line, pair[0], pair[1], place));
            }
        }
    }
    worst
}

fn assert_shape(points: usize, keep: &[usize], kept: &[usize]) {
    assert!(kept.windows(2).all(|p| p[0] < p[1]), "{kept:?}");
    assert!(kept.iter().all(|&i| i < points));
    if points > 0 {
        assert_eq!(kept.first(), Some(&0));
        assert_eq!(kept.last(), Some(&(points - 1)));
    }
    assert!(keep.iter().all(|i| kept.contains(i)), "{keep:?} {kept:?}");
}

/// A walk of small steps from a start, so that neighbouring points make a plausible line.
fn walk(length: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Point>> {
    (
        -60.0..60.0f64,
        -180.0..180.0f64,
        prop::collection::vec((-0.01..0.01f64, -0.01..0.01f64), length),
    )
        .prop_map(|(mut latitude, mut longitude, steps)| {
            steps
                .into_iter()
                .map(|(north, east)| {
                    latitude += north;
                    longitude += east;
                    if longitude > 180.0 {
                        longitude -= 360.0;
                    } else if longitude < -180.0 {
                        longitude += 360.0;
                    }
                    point(latitude, longitude)
                })
                .collect()
        })
}

// --- Criterion 1: order, ends, kept points ------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_result_is_of_the_line_with_its_ends_and_kept_points(
        points in walk(1..30),
        tolerance in 0.0..2000.0f64,
        keep in prop::collection::vec(0..30usize, 0..4),
    ) {
        let keep: Vec<usize> = keep.into_iter().filter(|&i| i < points.len()).collect();
        let line = track(&points);
        assert_shape(points.len(), &keep, &simplify(&line, tolerance, &keep, &[], &mut all));
        assert_shape(points.len(), &keep, &ranked(&rank(&line, &keep), tolerance));
        let values = rank(&line, &keep);
        prop_assert!(keep.iter().all(|&i| values[i].is_infinite()));
    }

    // --- Criterion 2: the bound ------------------------------------------------------------------

    #[test]
    fn every_place_of_a_track_is_within_the_tolerance(
        points in walk(2..30),
        tolerance in 1.0..2000.0f64,
    ) {
        let line = track(&points);
        for kept in [plain(&points, tolerance), ranked(&rank(&line, &[]), tolerance)] {
            let found = error(&line, &kept);
            prop_assert!(found <= tolerance * 1.01, "{found} of {tolerance}");
        }
    }

    // --- Criterion 5: nesting --------------------------------------------------------------------

    #[test]
    fn a_larger_tolerance_ranks_in_a_subset(
        points in walk(2..40),
        small in 0.0..500.0f64,
        more in 0.0..500.0f64,
    ) {
        let values = rank(&track(&points), &[]);
        let fine = ranked(&values, small);
        prop_assert!(ranked(&values, small + more).iter().all(|i| fine.contains(i)));
    }

    // --- Criterion 12: refused legs --------------------------------------------------------------

    #[test]
    fn a_refused_leg_is_never_made(
        points in walk(2..25),
        tolerance in 0.0..5000.0f64,
        refused in any::<u64>(),
        count in 2..25usize,
    ) {
        let line = track(&points);
        let test = |from: usize, to: usize| (refused >> ((from * 7 + to) % 64)) & 1 == 0;
        let good = |kept: &[usize]| kept.windows(2).all(|p| p[1] == p[0] + 1 || test(p[0], p[1]));
        let kept = simplify(&line, tolerance, &[], &[], &mut { test });
        prop_assert!(good(&kept), "{kept:?}");
        if let Some((kept, _)) = limit(&line, count, &[], &[], &mut { test }) {
            prop_assert!(good(&kept) && kept.len() <= count, "{kept:?}");
        }
    }
}

// --- Criteria 3, 10 and 11, checked on a plane ---------------------------------------------------

/// Metres north and east, and seconds since the one before.
type Step = (f64, f64, i64);

/// A walk of steps of up to a few hundred metres, at uneven times, with the plane places.
fn plane(
    length: std::ops::Range<usize>,
) -> impl Strategy<Value = (Vec<(f64, f64, f64)>, Vec<Point>)> {
    prop::collection::vec((-300.0..300.0f64, -300.0..300.0f64, 1..600i64), length).prop_map(
        |steps: Vec<Step>| {
            let (mut north, mut east, mut time) = (0.0, 0.0, 0);
            let places: Vec<(f64, f64, f64)> = steps
                .into_iter()
                .map(|(n, e, t)| {
                    (north, east, time) = (north + n, east + e, time + t);
                    (north, east, time as f64)
                })
                .collect();
            let mut points = metres(&places.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
            for (point, place) in points.iter_mut().zip(&places) {
                point.time = Some(place.2 as i64 * 1000);
            }
            (places, points)
        },
    )
}

/// The largest error of the leg from `a` to `b`, worked out on the plane, with or without time.
fn flat_error(places: &[(f64, f64, f64)], a: usize, b: usize, timed: bool) -> f64 {
    let (start, end) = (places[a], places[b]);
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let square = dx * dx + dy * dy;
    (a + 1..b)
        .map(|m| {
            let p = places[m];
            let along = |part: f64| {
                let part = part.clamp(0.0, 1.0);
                (start.0 + part * dx - p.0).hypot(start.1 + part * dy - p.1)
            };
            let shape = if square > 0.0 {
                along(((p.0 - start.0) * dx + (p.1 - start.1) * dy) / square)
            } else {
                along(0.0)
            };
            if timed {
                shape.max(along((p.2 - start.2) / (end.2 - start.2)))
            } else {
                shape
            }
        })
        .fold(0.0, f64::max)
}

fn untimed(points: &[Point]) -> Vec<Point> {
    points.iter().map(|p| Point { time: None, ..*p }).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn every_point_is_near_where_the_result_has_the_boat_then(
        (places, points) in plane(2..40),
        tolerance in 1.0..800.0f64,
    ) {
        let values = rank(&track(&points), &[]);
        for kept in [plain(&points, tolerance), ranked(&values, tolerance)] {
            for pair in kept.windows(2) {
                let found = flat_error(&places, pair[0], pair[1], true);
                prop_assert!(found <= tolerance * 1.01, "{found} of {tolerance}");
            }
        }
    }

    #[test]
    fn no_other_choice_of_points_is_smaller(
        (places, points) in plane(2..13),
        tolerance in 1.0..800.0f64,
        timed in any::<bool>(),
    ) {
        let points = if timed { points } else { untimed(&points) };
        let found = plain(&points, tolerance).len();
        let count = points.len();
        // Clearly within, so that two ways of measuring cannot disagree.
        let good: Vec<Vec<bool>> = (0..count)
            .map(|a| {
                (0..count)
                    .map(|b| {
                        b > a && (b == a + 1 || flat_error(&places, a, b, timed) <= tolerance * 0.99)
                    })
                    .collect()
            })
            .collect();
        let inner = count - 2;
        for choice in 0..(1u32 << inner) {
            let mut kept = vec![0];
            kept.extend((0..inner).filter(|bit| choice & (1 << bit) != 0).map(|bit| bit + 1));
            kept.push(count - 1);
            if kept.windows(2).all(|p| good[p[0]][p[1]]) {
                prop_assert!(found <= kept.len(), "{found} against {kept:?}");
            }
        }
    }

    #[test]
    fn no_new_leg_puts_a_mark_on_its_other_side(
        (_, points) in plane(2..25),
        marks in prop::collection::vec((-1500.0..1500.0f64, -1500.0..1500.0f64), 1..6),
        tolerance in 0.0..3000.0f64,
        count in 2..25usize,
    ) {
        let points = untimed(&points);
        let marks: Vec<Position> = metres(&marks).iter().map(|p| p.position).collect();
        let line = track(&points);
        let mut results = vec![simplify(&line, tolerance, &[], &marks, &mut all)];
        results.extend(limit(&line, count, &[], &marks, &mut all).map(|(kept, _)| kept));
        for kept in results {
            for pair in kept.windows(2).filter(|p| p[1] > p[0] + 1) {
                for &mark in &marks {
                    prop_assert_eq!(winding(&points, pair, mark), 0, "{:?} {:?}", &kept, mark);
                }
            }
        }
    }

    // --- Criterion 2 for routes ------------------------------------------------------------------

    #[test]
    fn every_place_of_a_route_is_within_the_tolerance(
        points in walk(2..10),
        methods in prop::collection::vec(any::<bool>(), 9),
        scale in 1.0..30.0f64,
        tolerance in 10.0..20_000.0f64,
    ) {
        // Longer legs than the walk's, so that rhumb lines and great circles differ.
        let first = points[0].position;
        let points: Vec<Point> = points
            .iter()
            .map(|p| {
                let north = p.position.latitude_degrees() - first.latitude_degrees();
                let east = p.position.longitude_degrees() - first.longitude_degrees();
                let east = east - 360.0 * (east / 360.0).round();
                point(
                    first.latitude_degrees() + north * scale,
                    first.longitude_degrees() + east * scale,
                )
            })
            .collect();
        let legs: Vec<LegMethod> = methods
            .iter()
            .map(|&circle| if circle { LegMethod::GreatCircle } else { LegMethod::Rhumb })
            .collect();
        let line = Line { points: &points, legs: Some(&legs) };
        let values = rank(&line, &[]);
        for kept in [
            simplify(&line, tolerance, &[], &[], &mut all),
            ranked(&values, tolerance),
        ] {
            let found = error(&line, &kept);
            prop_assert!(found <= tolerance * 1.01, "{found} of {tolerance}");
        }
    }

    // --- Criterion 8 -----------------------------------------------------------------------------

    #[test]
    fn the_criteria_hold_across_the_meridian_and_far_north_and_south(
        points in walk(2..20),
        place in 0..3usize,
        small in 1.0..500.0f64,
        more in 0.0..500.0f64,
    ) {
        // The same walk set down on the 180th meridian, at 85° north and at 85° south.
        let (latitude, longitude) = [(10.0, 180.0), (85.0, 0.0), (-85.0, 180.0)][place];
        let first = points[0].position;
        let points: Vec<Point> = points
            .iter()
            .map(|p| {
                let east = p.position.longitude_degrees() - first.longitude_degrees();
                let east = longitude + east - 360.0 * (east / 360.0).round();
                point(
                    latitude + p.position.latitude_degrees() - first.latitude_degrees(),
                    east - 360.0 * (east / 360.0).round(),
                )
            })
            .collect();
        let line = track(&points);
        let values = rank(&line, &[]);
        let fine = ranked(&values, small);
        prop_assert!(ranked(&values, small + more).iter().all(|i| fine.contains(i)));
        for kept in [plain(&points, small), fine] {
            assert_shape(points.len(), &[], &kept);
            let found = error(&line, &kept);
            prop_assert!(found <= small * 1.01, "{found} of {small}");
        }
    }
}

#[test]
fn route_legs_stay_within_the_tolerance_along_their_whole_length() {
    for leg_method in [LegMethod::Rhumb, LegMethod::GreatCircle] {
        // Legs of about 30 km, so that a new leg can replace some of them (SPEC-0175).
        let points: Vec<Point> = (0..12)
            .map(|i| {
                let i = f64::from(i);
                point(45.0 + 0.03 * (i * 1.7).sin(), -60.0 + 0.4 * i)
            })
            .collect();
        let legs = vec![leg_method; 11];
        let line = Line {
            points: &points,
            legs: Some(&legs),
        };
        for tolerance in [200.0, 2_000.0, 20_000.0] {
            for kept in [
                simplify(&line, tolerance, &[], &[], &mut all),
                ranked(&rank(&line, &[]), tolerance),
            ] {
                let found = error(&line, &kept);
                assert!(found <= tolerance * 1.01, "{found} of {tolerance}");
            }
        }
        assert!(simplify(&line, 20_000.0, &[], &[], &mut all).len() < 12);
    }
}

#[test]
fn a_point_where_the_kind_of_leg_changes_stays() {
    let points = metres(&[
        (0.0, 0.0),
        (0.0, 100.0),
        (0.0, 200.0),
        (0.0, 300.0),
        (0.0, 400.0),
    ]);
    let legs = [
        LegMethod::Rhumb,
        LegMethod::Rhumb,
        LegMethod::GreatCircle,
        LegMethod::GreatCircle,
    ];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    assert_eq!(simplify(&line, 1000.0, &[], &[], &mut all), [0, 2, 4]);
    assert_eq!(ranked(&rank(&line, &[]), 1000.0), [0, 2, 4]);
}

// --- SPEC-0175: new legs of a route ---------------------------------------------------------------

/// The length of the leg of a result from point `from` to point `to`, in metres.
fn length(line: &Line<'_>, from: usize, to: usize) -> f64 {
    leg(line, from, to).length().metres()
}

fn assert_new_legs_are_short(line: &Line<'_>, kept: &[usize]) {
    for pair in kept.windows(2).filter(|p| p[1] > p[0] + 1) {
        let found = length(line, pair[0], pair[1]);
        assert!(found <= 100_000.0, "{found} m in {kept:?}");
    }
}

#[test]
fn a_new_leg_of_a_route_is_at_most_100_km() {
    // Straight up a meridian, a point every 33 km: 660 km in all.
    let points: Vec<Point> = (0..21)
        .map(|i| point(30.0 + 0.3 * f64::from(i), -60.0))
        .collect();
    for method in [LegMethod::Rhumb, LegMethod::GreatCircle] {
        let legs = vec![method; 20];
        let line = Line {
            points: &points,
            legs: Some(&legs),
        };
        let kept = simplify(&line, 1000.0, &[], &[], &mut all);
        assert_new_legs_are_short(&line, &kept);
        // Three legs of 33 km are 99.8 km.
        assert_eq!(kept.len(), 8, "{kept:?}");
        assert!(limit(&line, 7, &[], &[], &mut all).is_none());
        let (cut, _) = limit(&line, 8, &[], &[], &mut all).expect("eight are enough");
        assert_new_legs_are_short(&line, &cut);
    }
    assert_eq!(plain(&points, 1000.0), [0, 20], "a track has no such limit");
}

#[test]
fn a_leg_that_the_route_has_stays_however_long() {
    let points = [point(30.0, -60.0), point(35.0, -60.0), point(35.1, -60.0)];
    let legs = [LegMethod::Rhumb; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    assert_eq!(simplify(&line, 1000.0, &[], &[], &mut all), [0, 1, 2]);
}

/// A walk made into a route: scaled about its start and set down at a latitude, so that legs of
/// all lengths up to beyond 100 km and both kinds are tried.
fn scaled(points: &[Point], latitude: f64, scale: f64) -> Vec<Point> {
    let first = points[0].position;
    points
        .iter()
        .map(|p| {
            let north = p.position.latitude_degrees() - first.latitude_degrees();
            let east = p.position.longitude_degrees() - first.longitude_degrees();
            let east = east - 360.0 * (east / 360.0).round();
            let east = first.longitude_degrees() + east * scale;
            point(
                latitude + north * scale,
                east - 360.0 * (east / 360.0).round(),
            )
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn stopping_early_changes_no_result(
        points in walk(2..60),
        latitude in -70.0..70.0f64,
        scale in 0.05..10.0f64,
        circle in any::<bool>(),
        tolerance in 1.0..5_000.0f64,
        marked in any::<prop::sample::Index>(),
    ) {
        let points = scaled(&points, latitude, scale);
        let method = if circle { LegMethod::GreatCircle } else { LegMethod::Rhumb };
        let legs = vec![method; points.len() - 1];
        let line = Line { points: &points, legs: Some(&legs) };
        let beside = points[marked.index(points.len())].position;
        let mark = at(beside.latitude_degrees() + 0.001, beside.longitude_degrees());
        let kept = simplify(&line, tolerance, &[], &[mark], &mut all);
        prop_assert_eq!(&kept, &exhaustive(&line, tolerance, &[], &[mark], &mut all));
        assert_new_legs_are_short(&line, &kept);
    }
}

#[test]
fn a_very_large_tolerance_is_not_stopped_early() {
    // Thousands of kilometres apart, where the flat maps about two points differ widely.
    let points = [point(30.0, 0.0), point(70.0, 60.0), point(30.5, 0.0)];
    let legs = [LegMethod::Rhumb; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    for tolerance in [5_100_000.0, 6_000_000.0] {
        assert_eq!(
            simplify(&line, tolerance, &[], &[], &mut all),
            exhaustive(&line, tolerance, &[], &[], &mut all),
            "{tolerance}"
        );
    }
}

#[test]
fn a_bending_leg_is_not_ruled_out_by_direction() {
    // A point, then 13 along one great circle at 70° N: the long leg bends away from the
    // directions of its first points.
    let (from, to) = (at(70.0, 0.0), at(70.0, 2.3));
    let ends = [
        Point {
            position: from,
            time: None,
        },
        Point {
            position: to,
            time: None,
        },
    ];
    let circle = [LegMethod::GreatCircle];
    let whole = Line {
        points: &ends,
        legs: Some(&circle),
    };
    let mut points = vec![point(69.95, -0.01)];
    points.extend((0..13).map(|i| Point {
        position: along(&whole, 0, 1, f64::from(i) / 12.0),
        time: None,
    }));
    let legs = vec![LegMethod::GreatCircle; 13];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    for tolerance in [2.0, 5.0] {
        assert_eq!(simplify(&line, tolerance, &[], &[], &mut all), [0, 1, 13]);
    }
    // The middle of the arc is hundreds of metres from the straight line between its ends, so
    // that line must not rule the leg out.
    let cut = Cut::new(&line);
    assert!(!cut.ruled_out(LegMethod::GreatCircle, 1, 13, 7, 2.0));
}

#[test]
fn the_limit_on_a_new_leg_is_exact_far_north() {
    // Two halves of a leg just under and just over 100 km, going east at 74° N.
    for (length, expected) in [(99_990.0, vec![0, 2]), (100_010.0, vec![0, 1, 2])] {
        let start = at(74.0, 10.0);
        let east = geodesy::Angle::from_degrees(90.0);
        let place = |metres| Point {
            position: rhumb_line::direct(start, east, geodesy::Distance::from_metres(metres))
                .expect("direct"),
            time: None,
        };
        let points = [place(0.0), place(length / 2.0), place(length)];
        let legs = [LegMethod::Rhumb; 2];
        let line = Line {
            points: &points,
            legs: Some(&legs),
        };
        assert_eq!(simplify(&line, 1000.0, &[], &[], &mut all), expected);
    }
}

/// A smooth course: legs of 2 to 40 km, each turning a little from the one before, so that new
/// legs near 100 km and bends near the tolerance are common.
fn curve() -> impl Strategy<Value = Vec<Point>> {
    (
        -73.0..73.0f64,
        -180.0..180.0f64,
        0.0..360.0f64,
        -3.0..3.0f64,
        prop::collection::vec((2_000.0..40_000.0f64, -0.3..0.3f64), 2..24),
    )
        .prop_map(|(latitude, longitude, mut course, turn, steps)| {
            let mut here = at(latitude, longitude);
            let mut points = vec![Point {
                position: here,
                time: None,
            }];
            for (length, wobble) in steps {
                course += turn + wobble;
                let next = geodesic::direct(
                    here,
                    geodesy::Angle::from_degrees(course),
                    geodesy::Distance::from_metres(length),
                )
                .expect("direct")
                .end;
                if next.latitude_degrees().abs() > 74.5 {
                    break;
                }
                here = next;
                points.push(Point {
                    position: here,
                    time: None,
                });
            }
            points
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn stopping_early_changes_no_result_on_long_curves(
        points in curve(),
        circle in any::<bool>(),
        tolerance in 1.0..3_000.0f64,
    ) {
        let method = if circle { LegMethod::GreatCircle } else { LegMethod::Rhumb };
        let legs = vec![method; points.len().saturating_sub(1)];
        let line = Line { points: &points, legs: Some(&legs) };
        let kept = simplify(&line, tolerance, &[], &[], &mut all);
        prop_assert_eq!(&kept, &exhaustive(&line, tolerance, &[], &[], &mut all));
        assert_new_legs_are_short(&line, &kept);
    }
}

// --- SPEC-0172: the rest of its criteria ------------------------------------------------------

// --- Criterion 3: time ---------------------------------------------------------------------------

#[test]
fn a_boat_that_stops_keeps_the_stop() {
    let mut points = metres(&[(0.0, 0.0), (0.0, 1000.0), (0.0, 1000.0), (0.0, 2000.0)]);
    for (point, seconds) in points.iter_mut().zip([0, 100, 900, 1000]) {
        point.time = Some(seconds * 1000);
    }
    assert_eq!(plain(&points, 50.0), [0, 1, 2, 3]);
    assert_eq!(ranked(&rank(&track(&points), &[]), 50.0), [0, 1, 2, 3]);
    let shape: Vec<Point> = points.iter().map(|p| Point { time: None, ..*p }).collect();
    assert_eq!(plain(&shape, 50.0), [0, 3]);
}

#[test]
fn a_steady_run_needs_only_its_ends_with_time_too() {
    let mut points = metres(&[(0.0, 0.0), (0.0, 300.0), (0.0, 600.0), (0.0, 900.0)]);
    for (i, point) in (0..).zip(points.iter_mut()) {
        point.time = Some(i * 30_000);
    }
    assert_eq!(plain(&points, 5.0), [0, 3]);
}

// --- Criterion 4: corners ------------------------------------------------------------------------

#[test]
fn a_corner_and_the_far_end_of_a_way_out_and_back_stay() {
    let corner = metres(&[
        (0.0, 0.0),
        (0.0, 500.0),
        (0.0, 1000.0),
        (500.0, 1000.0),
        (1000.0, 1000.0),
    ]);
    assert_eq!(plain(&corner, 20.0), [0, 2, 4]);
    let back = metres(&[
        (0.0, 0.0),
        (0.0, 500.0),
        (0.0, 1000.0),
        (0.0, 500.0),
        (0.0, 100.0),
    ]);
    assert_eq!(plain(&back, 20.0), [0, 2, 4]);
    assert_eq!(ranked(&rank(&track(&back), &[]), 20.0), [0, 2, 4]);
}

#[test]
fn a_turn_is_put_where_the_line_turns() {
    // Every leg is far longer than the tolerance, and many choices give three points.
    let points = metres(&[
        (0.0, 0.0),
        (90.0, 90.0),
        (180.0, 180.0),
        (270.0, 270.0),
        (180.0, 360.0),
        (90.0, 450.0),
        (0.0, 540.0),
    ]);
    assert_eq!(plain(&points, 100.0), [0, 3, 6]);
}

// --- Criterion 7: a number of points -------------------------------------------------------------

#[test]
fn a_line_is_cut_to_a_number_of_points() {
    let points: Vec<Point> = metres(
        &(0..60)
            .map(|i| {
                let i = f64::from(i);
                (400.0 * (i / 5.0).sin() + 3.0 * (i * 7.0).sin(), i * 100.0)
            })
            .collect::<Vec<_>>(),
    );
    let line = track(&points);
    let mut last = 0.0;
    for count in [40, 20, 10, 5] {
        let (kept, tolerance) = limit(&line, count, &[], &[], &mut all).expect("can be done");
        assert_shape(points.len(), &[], &kept);
        assert!(kept.len() <= count, "{kept:?}");
        assert!(tolerance >= last);
        assert!(error(&line, &kept) <= tolerance * 1.01 + 0.01);
        // The smallest tolerance found: clearly less needs more points.
        assert!(plain(&points, tolerance * 0.9 - 1.0).len() > count);
        last = tolerance;
    }
}

#[test]
fn a_number_that_the_kept_and_checked_points_pass_is_refused() {
    let points = metres(&[(0.0, 0.0), (0.0, 100.0), (0.0, 200.0), (0.0, 300.0)]);
    let line = track(&points);
    assert_eq!(limit(&line, 2, &[1], &[], &mut all), None);
    assert_eq!(limit(&line, 3, &[], &[], &mut |_, _| false), None);
    assert_eq!(limit(&line, 1, &[], &[], &mut all), None);
    let (kept, _) = limit(&line, 2, &[], &[], &mut all).expect("a straight line");
    assert_eq!(kept, [0, 3]);
}

// --- Criterion 8: awkward places -----------------------------------------------------------------

#[test]
fn lines_across_the_meridian_near_a_pole_and_of_few_points() {
    let across = [
        point(10.0, 179.99),
        point(10.0, 179.999),
        point(10.0, -179.99),
        point(10.0, -179.98),
    ];
    assert_eq!(plain(&across, 50.0), [0, 3]);
    let turning = [
        point(10.0, 179.99),
        point(10.01, -180.0),
        point(10.0, -179.99),
    ];
    assert_eq!(plain(&turning, 50.0), [0, 1, 2]);
    let polar = [
        point(89.999, 0.0),
        point(89.999, 85.0),
        point(89.999, 170.0),
    ];
    let line = track(&polar);
    assert!(error(&line, &plain(&polar, 20.0)) <= 20.2);
    let still = [point(1.0, 1.0); 5];
    assert_eq!(plain(&still, 0.0), [0, 4]);
    for few in [&still[..0], &still[..1], &still[..2]] {
        let expected: Vec<usize> = (0..few.len()).collect();
        assert_eq!(plain(few, 10.0), expected);
        assert_eq!(rank(&track(few), &[]).len(), few.len());
    }
}

#[test]
fn a_tolerance_that_is_none_leaves_nothing_out_that_matters() {
    let points = metres(&[(0.0, 0.0), (10.0, 100.0), (0.0, 200.0)]);
    for tolerance in [0.0, -5.0, f64::NAN] {
        assert_eq!(plain(&points, tolerance), [0, 1, 2]);
    }
}

#[test]
fn one_new_leg_replaces_at_most_the_span() {
    let points = metres(
        &(0..2500)
            .map(|i| (0.0, f64::from(i) * 2.0))
            .collect::<Vec<_>>(),
    );
    let kept = plain(&points, 10.0);
    assert_eq!(kept.len(), 4, "{kept:?}");
    assert!(kept.windows(2).all(|p| p[1] - p[0] <= MAX_SPAN));
}

// --- Criterion 9: anything goes in ---------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_line_ends_without_a_panic(
        raw in prop::collection::vec(
            (-90.0..=90.0f64, -180.0..=180.0f64, prop::option::of(any::<i64>())),
            0..12,
        ),
        tolerance in any::<f64>(),
        count in 0..12usize,
        keep in prop::collection::vec(any::<usize>(), 0..3),
    ) {
        let points: Vec<Point> = raw
            .iter()
            .map(|&(latitude, longitude, time)| Point { position: at(latitude, longitude), time })
            .collect();
        let line = track(&points);
        let marks: Vec<Position> = points.iter().step_by(3).map(|p| p.position).collect();
        rank(&line, &keep);
        simplify(&line, tolerance, &keep, &marks, &mut all);
        limit(&line, count, &keep, &marks, &mut all);
    }
}

// --- Criterion 11: marks -------------------------------------------------------------------------

#[test]
fn a_mark_is_passed_on_the_same_side() {
    // Round a buoy 20 m inside the turn, with a tolerance that would cut it off.
    for side in [1.0, -1.0] {
        let points = metres(&[
            (0.0, 0.0),
            (side * 0.0, 200.0),
            (side * 30.0, 240.0),
            (side * 60.0, 200.0),
            (side * 60.0, 0.0),
        ]);
        let buoy = metres(&[(side * 30.0, 215.0)])[0].position;
        let line = track(&points);
        let without = simplify(&line, 300.0, &[], &[], &mut all);
        assert_eq!(without, [0, 4]);
        let with = simplify(&line, 300.0, &[], &[buoy], &mut all);
        assert!(with.len() > 2, "{with:?}");
        assert_eq!(winding(&points, &with, buoy), 0, "{with:?}");
        let (cut, _) = limit(&line, 4, &[], &[buoy], &mut all).expect("four points are enough");
        assert_eq!(winding(&points, &cut, buoy), 0, "{cut:?}");
    }
}

#[test]
fn a_mark_far_from_the_turn_costs_no_points() {
    let points = metres(&[(0.0, 0.0), (30.0, 500.0), (0.0, 1000.0)]);
    let mark = metres(&[(-200.0, 500.0)])[0].position;
    assert_eq!(
        simplify(&track(&points), 50.0, &[], &[mark], &mut all),
        [0, 2]
    );
}

#[test]
fn a_mark_rounded_twice_keeps_both_roundings() {
    let lap = [
        (0.0, 0.0),
        (0.0, 300.0),
        (40.0, 340.0),
        (80.0, 300.0),
        (80.0, 0.0),
        (40.0, -40.0),
    ];
    let points = metres(&[&lap[..], &lap[..], &[(0.0, 0.0)]].concat());
    let buoy = metres(&[(40.0, 310.0)])[0].position;
    let kept = simplify(&track(&points), 1000.0, &[], &[buoy], &mut all);
    for pair in kept.windows(2) {
        assert_eq!(winding(&points, &[pair[0], pair[1]], buoy), 0, "{kept:?}");
    }
    assert!(kept.iter().any(|&i| (1..=3).contains(&i)));
    assert!(kept.iter().any(|&i| (7..=9).contains(&i)));
}

/// How often the loop of each new leg and the part it replaces goes round the mark, on a flat map.
fn winding(points: &[Point], kept: &[usize], mark: Position) -> i32 {
    let flat = |i: usize| {
        let p = points[i].position;
        (
            p.longitude_degrees() - mark.longitude_degrees(),
            p.latitude_degrees() - mark.latitude_degrees(),
        )
    };
    let mut total = 0;
    for pair in kept.windows(2) {
        let mut ring: Vec<(f64, f64)> = (pair[0]..=pair[1]).map(flat).collect();
        ring.push(flat(pair[0]));
        let mut turned = 0.0;
        for edge in ring.windows(2) {
            let ((ax, ay), (bx, by)) = (edge[0], edge[1]);
            turned += (ax * by - ay * bx).atan2(ax * bx + ay * by);
        }
        total += (turned / std::f64::consts::TAU).round().abs() as i32;
    }
    total
}

// --- The geometry underneath ---------------------------------------------------------------------

/// Metres in a degree of latitude on the sphere that distances are measured on.
const DEGREE: f64 = RADIUS * PI / 180.0;

fn near(found: f64, expected: f64) {
    assert!(
        (found - expected).abs() < 0.01,
        "{found} against {expected}"
    );
}

#[test]
fn an_angle_is_brought_within_half_a_turn() {
    for (angle, expected) in [
        (0.5, 0.5),
        (-0.5, -0.5),
        (PI, PI),
        (-PI, -PI),
        (PI + 0.5, 0.5 - PI),
        (-PI - 0.5, PI - 0.5),
        (2.0 * TAU + 0.25, 0.25),
    ] {
        near(wrapped(angle), expected);
    }
}

#[test]
fn places_are_measured_on_a_flat_map_about_the_first() {
    let (east, north) = offset(at(60.0, 10.0), at(61.0, 12.0));
    near(east, 2.0 * DEGREE * 0.5);
    near(north, DEGREE);
    let (east, _) = offset(at(0.0, 179.0), at(0.0, -179.0));
    near(east, 2.0 * DEGREE);
}

#[test]
fn the_distance_to_a_piece_is_to_its_nearest_place() {
    let (a, b) = (at(60.0, 10.0), at(60.0, 12.0));
    // Beside the middle, before the start and past the end.
    near(from_piece(at(60.0, 11.0), a, b), 0.0);
    near(from_piece(at(59.0, 11.0), a, b), DEGREE);
    near(from_piece(at(60.0, 9.0), a, b), DEGREE * 0.5);
    near(from_piece(at(60.0, 13.0), a, b), DEGREE * 0.5);
    // A piece that runs north east: the foot is inside it.
    let (a, b) = (at(0.0, 0.0), at(1.0, 1.0));
    // East and west shrink with the cosine of the latitude of the place measured.
    let narrow = 1f64.to_radians().cos();
    near(
        from_piece(at(1.0, 0.0), a, b),
        DEGREE * narrow / narrow.hypot(1.0),
    );
    // A piece of no length.
    near(from_piece(at(1.0, 0.0), a, a), DEGREE);
}

#[test]
fn a_route_leg_is_cut_into_pieces_by_its_length() {
    let from = at(0.0, 0.0);
    let pieces = |degrees: f64, method| places(from, at(0.0, degrees), method).len() - 1;
    let along = |metres: f64| metres / 111_319.49;
    for method in [LegMethod::Rhumb, LegMethod::GreatCircle] {
        assert_eq!(pieces(along(1_500.0), Some(method)), 1);
        assert_eq!(pieces(along(10_000.0), Some(method)), 16);
        assert_eq!(pieces(along(61_000.0), Some(method)), 31);
        assert_eq!(pieces(along(301_000.0), Some(method)), 50);
        assert_eq!(pieces(along(1_990_000.0), Some(method)), 100);
    }
    assert_eq!(pieces(10.0, None), 1);
    // The places are evenly along the leg.
    let found = places(from, at(0.0, along(10_000.0)), Some(LegMethod::Rhumb));
    near(found[4].longitude_degrees() * 111_319.49, 2_500.0);
}

#[test]
fn a_route_is_judged_between_its_points_too() {
    // Great circles far north leave the rhumb line between their ends.
    let points = [point(60.0, 0.0), point(60.0, 40.0), point(60.0, 80.0)];
    let legs = [LegMethod::GreatCircle; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    let values = rank(&line, &[]);
    let found = error(&line, &[0, 2]);
    assert!(
        (values[1] - found).abs() <= found * 0.01,
        "{values:?} {found}"
    );
}

#[test]
fn time_along_a_route_leg_goes_evenly() {
    // Halfway in time, the boat is halfway along the new leg and not where it was.
    let mut points = [point(0.0, 0.0), point(0.0, 0.3), point(0.0, 1.0)];
    for (point, seconds) in points.iter_mut().zip([0, 500, 1000]) {
        point.time = Some(seconds * 1000);
    }
    let legs = [LegMethod::Rhumb; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    let values = rank(&line, &[]);
    near(values[1] / (0.2 * DEGREE), 1.0);
}

#[test]
fn a_point_that_stays_is_not_one_where_the_kind_stays() {
    let points = metres(&[(0.0, 0.0), (0.0, 100.0), (0.0, 200.0), (0.0, 300.0)]);
    let legs = [LegMethod::Rhumb; 3];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    assert_eq!(Cut::new(&line).forced(&[]), [0, 3]);
    assert_eq!(Cut::new(&line).forced(&[2, 9]), [0, 2, 3]);
}

// --- The margins of stopping early (SPEC-0175) ---------------------------------------------------

#[test]
fn a_route_leg_bends_more_further_north_and_as_a_great_circle() {
    // 0.5 (rhumb line) or 1.5 (great circle) × tan(φ + 1.5°) × 100 km / 2R.
    let expected = |factor: f64, degrees: f64| {
        factor * degrees.to_radians().tan() * 100_000.0 / (2.0 * 6_371_008.8)
    };
    for (latitude, at_most) in [(0.0, 1.5), (45.0, 46.5), (-45.0, 46.5)] {
        let latitude = f64::to_radians(latitude);
        let rhumb = bend(LegMethod::Rhumb, latitude);
        assert!((rhumb - expected(0.5, at_most)).abs() < 1e-12, "{rhumb}");
        let circle = bend(LegMethod::GreatCircle, latitude);
        assert!((circle - expected(1.5, at_most)).abs() < 1e-12, "{circle}");
    }
    // No further than a little past the latitude where the flat map stops being used.
    let north = bend(LegMethod::Rhumb, f64::to_radians(80.0));
    assert!((north - expected(0.5, 81.5)).abs() < 1e-12, "{north}");
    let far = bend(LegMethod::Rhumb, f64::to_radians(88.0));
    assert!((far - expected(0.5, (POLAR + 0.03).to_degrees())).abs() < 1e-12);
    // At 45°, a leg of 100 km stays within 206 m of its chord, and one half as long a quarter.
    let whole = sag(LegMethod::Rhumb, f64::to_radians(45.0), 100_000.0);
    assert!((whole - 103.4).abs() < 0.5, "{whole}");
    let half = sag(LegMethod::Rhumb, f64::to_radians(45.0), 50_000.0);
    assert!((half - whole / 4.0).abs() < 1e-9, "{half}");
}

#[test]
fn the_margins_of_measuring_and_of_reach() {
    near(slack(100.0), 102.01);
    near(slack(0.0), 0.01);
    assert!(!too_far(120_000.0));
    assert!(too_far(120_001.0));
    // Within reach up to the longest new leg and the tolerance, stretched.
    assert!(!out_of_reach(132_000.0, 10_000.0));
    assert!(out_of_reach(132_001.0, 10_000.0));
    assert!(!out_of_reach(1_000_000.0, 100_001.0));
    assert!(out_of_reach(240_001.0, 100_000.0));
}

#[test]
fn a_leg_is_ruled_out_by_one_point_only_where_that_is_sure() {
    // 3 km going east at 40° N, with the middle point 500 m north.
    let points = metres(&[(0.0, 0.0), (500.0, 1500.0), (0.0, 3000.0)]);
    let legs = [LegMethod::Rhumb; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    let mut cut = Cut::new(&line);
    let ruled_out =
        |cut: &Cut<'_>, first, tolerance| cut.ruled_out(LegMethod::Rhumb, 0, 2, first, tolerance);
    assert!(ruled_out(&cut, 1, 400.0));
    assert!(!ruled_out(&cut, 1, 600.0));
    // Only a point between the ends says anything.
    assert!(!ruled_out(&cut, 0, 400.0));
    assert!(!ruled_out(&cut, 2, 400.0));
    cut.early = false;
    assert!(!ruled_out(&cut, 1, 400.0));
    cut.early = true;
    cut.flat = false;
    assert!(!ruled_out(&cut, 1, 400.0));
}

#[test]
fn how_long_a_new_leg_is_does_not_depend_on_the_flat_map() {
    for (length, long) in [(90_000.0, false), (110_000.0, true), (500_000.0, true)] {
        let points = metres(&[(0.0, 0.0), (0.0, length)]);
        let legs = [LegMethod::Rhumb];
        let line = Line {
            points: &points,
            legs: Some(&legs),
        };
        let mut cut = Cut::new(&line);
        assert_eq!(cut.too_long(LegMethod::Rhumb, 0, 1), long);
        cut.flat = false;
        assert_eq!(cut.too_long(LegMethod::Rhumb, 0, 1), long);
    }
}

// --- SPEC-0175, criteria 11 and 12: above 75 degrees ------------------------------------------------

/// How many new legs a search measured.
fn legs_measured(line: &Line<'_>, tolerance: f64) -> usize {
    let cut = Cut::new(line);
    let forced = cut.forced(&[]);
    let mut known = HashMap::new();
    fewest(&cut, &forced, tolerance, &[], &mut all, Some(&mut known));
    known.len()
}

// SPEC-0175, criterion 11.
#[test]
fn a_line_far_north_is_not_tried_leg_by_leg() {
    // A coastal route of 400 points some 450 m apart, at 76 and at 83 degrees.
    for latitude in [76.0, 83.0] {
        let points: Vec<Point> = (0..400)
            .map(|i| {
                let i = f64::from(i);
                let north = 0.004 * i + 0.001 * (i * 0.9).sin();
                point(
                    latitude + north / 4.0,
                    10.0 + 0.01 * i + 0.05 * (i / 20.0).sin(),
                )
            })
            .collect();
        let legs = vec![LegMethod::Rhumb; points.len() - 1];
        for legs in [Some(&legs[..]), None] {
            let line = Line {
                points: &points,
                legs,
            };
            // Without the early stop every one of the 79 000 pairs is measured.
            let measured = legs_measured(&line, 100.0);
            assert!(measured < 30_000, "{latitude}: {measured}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // SPEC-0175, criterion 12.
    #[test]
    fn stopping_early_changes_no_result_far_north_and_south(
        points in walk(2..50),
        latitude in 74.0..83.9f64,
        south in any::<bool>(),
        scale in 0.05..10.0f64,
        kind in 0..3u8,
        tolerance in 1.0..5_000.0f64,
    ) {
        let latitude = if south { -latitude } else { latitude };
        let points = scaled(&points, latitude, scale);
        if points.iter().all(|p| p.position.latitude_degrees().abs() < 84.0) {
            let method = if kind == 1 { LegMethod::GreatCircle } else { LegMethod::Rhumb };
            let legs = vec![method; points.len() - 1];
            let line = Line { points: &points, legs: (kind > 0).then_some(&legs[..]) };
            let kept = simplify(&line, tolerance, &[], &[], &mut all);
            prop_assert_eq!(&kept, &exhaustive(&line, tolerance, &[], &[], &mut all));
        }
    }

    // SPEC-0175, criterion 12: long legs that turn, where how legs bend counts most.
    #[test]
    fn stopping_early_changes_no_result_on_long_curves_far_north(
        latitude in 75.0..82.0f64,
        longitude in -180.0..180.0f64,
        start in 0.0..360.0f64,
        steps in prop::collection::vec((2_000.0..40_000.0f64, -0.3..0.3f64), 2..24),
        circle in any::<bool>(),
        tolerance in 1.0..3_000.0f64,
    ) {
        let mut here = at(latitude, longitude);
        let mut course = start;
        let mut points = vec![Point { position: here, time: None }];
        for (length, wobble) in steps {
            course += wobble;
            let along = geodesy::Distance::from_metres(length);
            let next = geodesic::direct(here, geodesy::Angle::from_degrees(course), along)
                .expect("direct")
                .end;
            if next.latitude_degrees().abs() > 83.5 {
                break;
            }
            here = next;
            points.push(Point { position: here, time: None });
        }
        let method = if circle { LegMethod::GreatCircle } else { LegMethod::Rhumb };
        let legs = vec![method; points.len().saturating_sub(1)];
        let line = Line { points: &points, legs: Some(&legs) };
        let kept = simplify(&line, tolerance, &[], &[], &mut all);
        prop_assert_eq!(&kept, &exhaustive(&line, tolerance, &[], &[], &mut all));
    }
}

// SPEC-0175, criterion 12: how much the two flat maps can differ.
#[test]
fn a_distance_can_be_longer_on_the_map_about_another_latitude() {
    let (equator, sixty) = (at(0.0, 0.0), at(60.0, 0.0));
    assert!((apart(equator, sixty) - 2.0).abs() < 1e-9);
    assert!((apart(sixty, equator) - 2.0).abs() < 1e-9);
    assert!((apart(sixty, sixty) - 1.0).abs() < 1e-12);
}

// SPEC-0175, criterion 12: a leg is ruled out only past its bend, measured on the point's map.
#[test]
fn a_leg_is_ruled_out_just_past_how_far_it_bends() {
    let points = [at(70.0, 10.0), at(70.35, 10.3), at(70.6, 11.0)].map(|position| Point {
        position,
        time: None,
    });
    let legs = [LegMethod::Rhumb; 2];
    let line = Line {
        points: &points,
        legs: Some(&legs),
    };
    let cut = Cut::new(&line);
    let (from, point, to) = (points[0].position, points[1].position, points[2].position);
    let (east, north) = offset(from, to);
    let longest = east.hypot(north) * STRETCH;
    let bent = sag(LegMethod::Rhumb, from.latitude_radians(), longest) * apart(from, point);
    let off = from_piece(point, from, to);
    for (past, ruled) in [(0.5, true), (-0.5, false)] {
        // The tolerance that leaves the point this far beyond the bend.
        let tolerance = (off - bent - past - 0.01) / 1.02;
        assert!(tolerance > 0.0);
        let found = cut.ruled_out(LegMethod::Rhumb, 0, 2, 1, tolerance);
        assert_eq!(found, ruled, "{past}");
    }
}
