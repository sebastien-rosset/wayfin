//! SPEC-0158 criteria 1, 5 and 6 in the pipeline: the date keeper's date reaches the course.

use super::*;

use engine_api::{Id, Leg, Route, RoutePoint, Saved};
use geodesy::Position;

/// 2026-12-01, when these tests say the app was built.
const BUILT: i64 = 1_796_083_200_000;
/// 2026-12-20T12:00:00Z.
const NOON: i64 = 1_797_768_000_000;

fn rmc(second: u32) -> Vec<u8> {
    sentence(&format!(
        "GPRMC,1200{second:02}.00,A,4807.038,N,01131.000,E,5.0,90.0,201226,,,A"
    ))
}

/// Follows a route after one report, and says when it was activated then and after a second one.
fn followed(computer: i64) -> (Option<i64>, Option<i64>) {
    let mut p = Pipeline::build(std::iter::once(Source {
        name: "gps".to_owned(),
        ..Source::default()
    }));
    p.set_built(BUILT);
    p.set_computer_clock(computer, ms(0));
    let point = |latitude| RoutePoint {
        extras: Default::default(),
        position: Position::from_degrees(latitude, 11.5).expect("a position"),
        name: String::new(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
    };
    let route = Saved {
        id: Id::parse(&"a".repeat(32)).expect("an id"),
        revision: 1,
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "North".to_owned(),
            note: String::new(),
            points: vec![point(48.2), point(48.3)],
        },
    };
    line(&mut p, 0, 1000, rmc(1));
    p.tick(ms(1000));
    p.navigate(ms(1000), |course, from, alerts, at| {
        course.follow(&route, false, 0, from, alerts, at)
    })
    .expect("followed");
    let activated = |p: &Pipeline| p.course().0.and_then(|c| c.route).and_then(|r| r.activated);
    let first = activated(&p);
    line(&mut p, 0, 2000, rmc(2));
    p.tick(ms(2000));
    (first, activated(&p))
}

#[test]
fn an_activation_before_any_date_is_dated_by_the_satellites() {
    assert_eq!(followed(0), (None, Some(NOON + 1000)));
}

#[test]
fn a_wrong_computer_clock_is_recorded_and_then_corrected() {
    let wrong = NOON + 3_600_000;
    assert_eq!(followed(wrong), (Some(wrong + 1000), Some(NOON + 1000)));
}
