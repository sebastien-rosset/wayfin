//! A route with fewer points (SPEC-0175).

use engine_api::{
    ChartQueryError, CheckedSimplifyError, Fit, Id, Invalid, Leg, LegMethod, LibraryError,
    MAX_MARKS, Route, RoutePoint, Saved, Simplified, Simplify,
};

use super::super::*;
use super::at;

/// Points about 100 m apart going east at 40° N, each `north` metres off the straight line.
fn saved(north: &[f64]) -> Saved<Route> {
    let points = north
        .iter()
        .enumerate()
        .map(|(i, north)| RoutePoint {
            extras: Default::default(),
            position: at(
                40.0 + north / 111_035.0,
                -70.0 + i as f64 * 100.0 / 85_394.0,
            ),
            name: String::new(),
            waypoint: None,
            leg: Leg::default(),
            margins: None,
        })
        .collect();
    Saved {
        id: Id::parse(&"0".repeat(32)).expect("id"),
        revision: 3,
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "Home".to_owned(),
            note: "By the outer passage".to_owned(),
            points,
        },
    }
}

/// A route with one corner, 300 m north, in the middle.
fn bent() -> Saved<Route> {
    saved(&[0.0, 1.0, 0.0, 1.0, 300.0, 1.0, 0.0, 1.0, 0.0])
}

fn request(fit: Fit) -> Simplify {
    Simplify {
        fit,
        keep_named: true,
        keep: Vec::new(),
        marks: Vec::new(),
    }
}

fn done(route: &Saved<Route>, request: &Simplify) -> Simplified {
    let found = simplified(route, request).expect("simplified");
    assert_eq!(found.revision, route.revision);
    assert_eq!(found.route.name, route.data.name);
    assert_eq!(found.route.note, route.data.note);
    let points: Vec<RoutePoint> = found
        .kept
        .iter()
        .map(|&i| route.data.points[i].clone())
        .collect();
    assert_eq!(found.route.points, points, "points are unchanged");
    assert_eq!(check_route(&found.route), Ok(()), "it can be saved");
    found
}

#[test]
fn within_a_tolerance_the_corner_stays() {
    let found = done(&bent(), &request(Fit::Within(10.0)));
    assert_eq!(found.kept, [0, 3, 4, 5, 8]);
    assert!((found.tolerance - 10.0).abs() < f64::EPSILON);
    let found = done(&bent(), &request(Fit::Within(1000.0)));
    assert_eq!(found.kept, [0, 8]);
}

#[test]
fn at_most_a_count_says_the_tolerance_it_took() {
    let found = done(&bent(), &request(Fit::AtMost(3)));
    assert!(found.kept.len() <= 3, "{:?}", found.kept);
    assert!(found.kept.contains(&4));
    assert!(found.tolerance > 0.0 && found.tolerance < 300.0);
    let whole = done(&bent(), &request(Fit::AtMost(9)));
    assert_eq!(whole.kept.len(), 9);
    assert!(whole.tolerance.abs() < f64::EPSILON);
}

#[test]
fn a_route_that_is_short_enough_keeps_every_point() {
    // A point twice, and points on a straight line, which a tolerance of 0 would leave out.
    let mut twice = saved(&[0.0, 0.0, 0.0]);
    twice.data.points[1].position = twice.data.points[0].position;
    let meridian = {
        let mut route = saved(&[0.0, 0.0, 0.0]);
        for (i, point) in route.data.points.iter_mut().enumerate() {
            point.position = at(40.0 + i as f64 * 0.001, -70.0);
        }
        route
    };
    for route in [twice, meridian] {
        for count in [3, 10] {
            let found = done(&route, &request(Fit::AtMost(count)));
            assert_eq!(found.kept, [0, 1, 2]);
            assert!(found.tolerance.abs() < f64::EPSILON);
        }
    }
}

#[test]
fn named_points_and_points_from_waypoints_stay_when_asked() {
    let mut route = bent();
    route.data.points[2].name = "Gate".to_owned();
    route.data.points[6].waypoint = Id::parse(&"1".repeat(32));
    let mut asked = request(Fit::Within(1000.0));
    assert_eq!(done(&route, &asked).kept, [0, 2, 6, 8]);
    asked.keep_named = false;
    assert_eq!(done(&route, &asked).kept, [0, 8]);
    asked.keep = vec![7];
    assert_eq!(done(&route, &asked).kept, [0, 7, 8]);
}

#[test]
fn a_change_of_leg_method_or_cross_track_limit_keeps_the_point_between() {
    let mut route = saved(&[0.0; 5]);
    for point in &mut route.data.points[3..] {
        point.leg.method = LegMethod::GreatCircle;
    }
    assert_eq!(done(&route, &request(Fit::Within(1000.0))).kept, [0, 2, 4]);
    let mut route = saved(&[0.0; 5]);
    for point in &mut route.data.points[1..] {
        point.leg.cross_track_limit = Some(100.0);
    }
    route.data.points[3].leg.cross_track_limit = Some(50.0);
    assert_eq!(
        done(&route, &request(Fit::Within(1000.0))).kept,
        [0, 2, 3, 4]
    );
    // An arrival radius is the point's own, and keeps nothing.
    let mut route = saved(&[0.0; 5]);
    route.data.points[2].leg.arrival_radius = Some(100.0);
    assert_eq!(done(&route, &request(Fit::Within(1000.0))).kept, [0, 4]);
}

#[test]
fn a_mark_is_passed_on_the_same_side() {
    // The mark is inside the corner: a straight line would pass it on the other side.
    let mut asked = request(Fit::Within(1000.0));
    asked.marks = vec![at(40.0 + 100.0 / 111_035.0, -70.0 + 400.0 / 85_394.0)];
    assert_eq!(done(&bent(), &asked).kept, [0, 4, 8]);
    // What the mark holds is also the fewest that can be asked for.
    asked.fit = Fit::AtMost(2);
    assert_eq!(
        simplified(&bent(), &asked),
        Err(LibraryError::CannotFit { fewest: 3 })
    );
}

#[test]
fn a_count_that_cannot_be_reached_says_the_fewest() {
    let mut route = bent();
    route.data.points[2].name = "Gate".to_owned();
    let refused = simplified(&route, &request(Fit::AtMost(2)));
    assert_eq!(refused, Err(LibraryError::CannotFit { fewest: 3 }));
    assert!(done(&route, &request(Fit::AtMost(3))).kept.len() == 3);
}

#[test]
fn a_request_that_is_not_valid_names_the_field() {
    let refused = |change: fn(&mut Simplify)| {
        let mut asked = request(Fit::Within(10.0));
        change(&mut asked);
        simplified(&bent(), &asked).map(|_| ())
    };
    let invalid = |field| Err(LibraryError::Invalid(Invalid(field)));
    assert_eq!(refused(|r| r.fit = Fit::Within(-1.0)), invalid("tolerance"));
    assert_eq!(
        refused(|r| r.fit = Fit::Within(f64::NAN)),
        invalid("tolerance")
    );
    assert_eq!(refused(|r| r.fit = Fit::Within(0.0)), Ok(()));
    assert_eq!(refused(|r| r.fit = Fit::AtMost(0)), invalid("count"));
    assert_eq!(refused(|r| r.keep = vec![9]), invalid("keep"));
    assert_eq!(refused(|r| r.keep = vec![8]), Ok(()));
    assert_eq!(
        refused(|r| r.marks = vec![at(0.0, 0.0); MAX_MARKS + 1]),
        invalid("marks")
    );
    assert_eq!(refused(|r| r.marks = vec![at(0.0, 0.0); MAX_MARKS]), Ok(()));
}

#[test]
fn a_route_of_one_point_is_left_as_it_is() {
    let route = saved(&[0.0]);
    assert_eq!(done(&route, &request(Fit::AtMost(1))).kept, [0]);
    assert_eq!(done(&route, &request(Fit::Within(5.0))).kept, [0]);
}

/// Whether a new leg in place of `part` keeps clear of the corner of [`bent`]: no leg that spans it
/// and ends beside it does.
fn refusing<'a>(
    refused: &'a [(f64, f64)],
    asked: &'a mut usize,
) -> impl FnMut(&[RoutePoint]) -> Result<bool, ChartQueryError> + 'a {
    move |part| {
        *asked += 1;
        assert!(part.len() > 2, "a saved leg is not asked about");
        let (from, to) = (&part[0], &part[part.len() - 1]);
        let longitudes = (
            from.position.longitude_degrees(),
            to.position.longitude_degrees(),
        );
        Ok(!refused
            .iter()
            .any(|&(west, east)| longitudes.0 <= west && longitudes.1 >= east))
    }
}

/// The longitudes of the points `a` and `b` of [`saved`], as a stretch that no leg may span.
fn spanning(a: usize, b: usize) -> (f64, f64) {
    let of = |i: usize| -70.0 + i as f64 * 100.0 / 85_394.0;
    (of(a) + 1e-7, of(b) - 1e-7)
}

#[test]
fn a_new_leg_that_the_check_blocks_is_not_used() {
    // Criterion 13. No new leg may span the second point to the third, or run from before the
    // fourth to past it.
    let route = bent();
    let free = done(&route, &request(Fit::Within(1000.0)));
    assert_eq!(free.kept, [0, 8]);
    let refused = [spanning(1, 2)];
    let mut asked = 0;
    let found = simplified_checked(
        &route,
        &request(Fit::Within(1000.0)),
        &mut refusing(&refused, &mut asked),
    )
    .expect("simplified");
    assert!(asked > 0);
    assert!(
        found
            .kept
            .windows(2)
            .all(|w| !(w[0] <= 1 && w[1] >= 2) || w[1] - w[0] == 1)
    );
    assert!(
        found.kept.len() < 9 && found.kept.len() > 2,
        "{:?}",
        found.kept
    );
    assert!(found.kept.contains(&1) && found.kept.contains(&2));
    // A leg of the saved route that stays is not asked about.
    let mut asked = 0;
    let every = [(-180.0, 180.0)];
    let all = simplified_checked(
        &route,
        &request(Fit::Within(0.0)),
        &mut refusing(&every, &mut asked),
    )
    .expect("simplified");
    assert_eq!(all.kept, (0..9).collect::<Vec<_>>());
}

#[test]
fn a_count_that_the_check_does_not_allow_says_the_fewest_that_it_does() {
    // Criterion 14.
    let route = bent();
    let refused = [spanning(1, 2), spanning(6, 7)];
    let mut asked = 0;
    let Err(CheckedSimplifyError::Library(LibraryError::CannotFit { fewest })) = simplified_checked(
        &route,
        &request(Fit::AtMost(2)),
        &mut refusing(&refused, &mut asked),
    ) else {
        panic!("it fits");
    };
    assert!(fewest > 2);
    let found = simplified_checked(
        &route,
        &request(Fit::AtMost(fewest)),
        &mut refusing(&refused, &mut asked),
    )
    .expect("it fits");
    assert_eq!(found.kept.len(), fewest);
}

#[test]
fn a_check_that_fails_and_a_bad_request_give_no_route() {
    // Criterion 15.
    let mut failing = |_: &[RoutePoint]| Err(ChartQueryError::Failed("disk".to_owned()));
    assert_eq!(
        simplified_checked(&bent(), &request(Fit::Within(1000.0)), &mut failing),
        Err(CheckedSimplifyError::Chart(ChartQueryError::Failed(
            "disk".to_owned()
        )))
    );
    assert_eq!(
        simplified_checked(&bent(), &request(Fit::AtMost(0)), &mut failing),
        Err(CheckedSimplifyError::Library(LibraryError::Invalid(
            Invalid("count")
        )))
    );
}
