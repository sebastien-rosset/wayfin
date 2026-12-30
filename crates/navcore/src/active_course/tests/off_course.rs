//! The warning for a boat farther off its leg than the leg allows.

use engine_api::{Alert, Condition, Priority};

use super::*;

/// The route's second point is due north of the first; this is `east` metres off that leg.
fn beside(east: f64) -> Option<Fix> {
    let bearing = if east < 0.0 { 270.0 } else { 90.0 };
    fix(off(here(48.05, -4.0), bearing, east.abs()))
}

/// Following the route to its second point, with `limit` on the leg that ends there.
fn limited(limit: Option<f64>) -> (Navigator, Alerts) {
    let mut route = route();
    route.data.points[1].leg.cross_track_limit = limit;
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let from = Some(here(48.0, -4.0));
    course
        .follow(&route, false, 1, from, &mut alerts, secs(0))
        .expect("followed");
    (course, alerts)
}

fn warning(alerts: &Alerts) -> Option<Alert> {
    let list = alerts.cell().load();
    list.iter()
        .find(|alert| alert.identity.kind == OFF_COURSE)
        .cloned()
}

fn run(
    course: &mut Navigator,
    alerts: &mut Alerts,
    seconds: std::ops::RangeInclusive<u64>,
    to: Option<Fix>,
) {
    for at in seconds {
        tick(course, alerts, at, to);
    }
}

fn condition(alerts: &Alerts) -> Option<Condition> {
    warning(alerts).map(|alert| alert.condition)
}

// SPEC-0143, criterion 15.
#[test]
fn ten_seconds_outside_the_limit_raises_one_warning_on_either_side() {
    for side in [150.0, -150.0] {
        let (mut course, mut alerts) = limited(Some(100.0));
        run(&mut course, &mut alerts, 1..=10, beside(side));
        assert_eq!(warning(&alerts), None);
        run(&mut course, &mut alerts, 11..=30, beside(side));
        let raised = warning(&alerts).expect("raised");
        assert_eq!(raised.priority, Priority::Warning);
        assert_eq!(raised.details.text.as_deref(), Some("North"));
        let value = |name: &str| {
            let found = raised.details.values.iter().find(|(n, _)| n == name);
            found.expect("a value").1
        };
        assert!(close(value("distance"), 150.0, 1.0));
        assert!(close(value("limit"), 100.0, 0.0));
        assert_eq!(alerts.cell().load().len(), 1);
    }
}

// SPEC-0143, criterion 15.
#[test]
fn a_shorter_excursion_raises_nothing() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 1..=9, beside(150.0));
    run(&mut course, &mut alerts, 10..=10, beside(50.0));
    run(&mut course, &mut alerts, 11..=19, beside(150.0));
    assert_eq!(warning(&alerts), None);
}

// SPEC-0143, criterion 16.
#[test]
fn ten_seconds_back_within_the_limit_ends_it() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 0..=10, beside(150.0));
    run(&mut course, &mut alerts, 11..=20, beside(50.0));
    assert_eq!(condition(&alerts), Some(Condition::Active));
    run(&mut course, &mut alerts, 21..=21, beside(50.0));
    assert_eq!(condition(&alerts), Some(Condition::Ended));
}

// SPEC-0143, criterion 16.
#[test]
fn a_change_of_leg_ends_it_at_once() {
    let changes: [fn(&mut Navigator, &mut Alerts); 4] = [
        |course, alerts| course.stop(alerts, secs(11)),
        |course, alerts| {
            course
                .step_point(true, None, alerts, secs(11))
                .expect("stepped");
        },
        |course, alerts| {
            let to = CoursePoint {
                position: here(48.2, -4.0),
                name: String::new(),
            };
            let from = Some(here(48.0, -4.0));
            course.go_to(to, from, alerts, secs(11)).expect("gone to");
        },
        |course, alerts| {
            let from = Some(here(48.0, -4.0));
            course
                .follow(&route(), false, 2, from, alerts, secs(11))
                .expect("followed");
        },
    ];
    for change in changes {
        let (mut course, mut alerts) = limited(Some(100.0));
        run(&mut course, &mut alerts, 0..=10, beside(150.0));
        assert_eq!(condition(&alerts), Some(Condition::Active));
        change(&mut course, &mut alerts);
        assert_eq!(condition(&alerts), Some(Condition::Ended));
    }
}

// SPEC-0143, criterion 16.
#[test]
fn arriving_ends_it_at_once() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 0..=10, beside(150.0));
    // Past the end of the leg, wide of the point.
    let past = fix(off(here(48.11, -4.0), 90.0, 500.0));
    run(&mut course, &mut alerts, 11..=11, past);
    assert_eq!(condition(&alerts), Some(Condition::Ended));
}

// SPEC-0143, criterion 17.
#[test]
fn without_a_position_it_is_unknown_and_not_ended() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 0..=10, beside(150.0));
    run(&mut course, &mut alerts, 11..=60, None);
    assert_eq!(condition(&alerts), Some(Condition::Unknown));
    // Ten seconds within it are counted from the position's return.
    run(&mut course, &mut alerts, 61..=70, beside(50.0));
    assert_ne!(condition(&alerts), Some(Condition::Ended));
    run(&mut course, &mut alerts, 71..=71, beside(50.0));
    assert_eq!(condition(&alerts), Some(Condition::Ended));
}

// SPEC-0143, criterion 17.
#[test]
fn a_position_that_returns_within_the_limit_does_not_say_it_again() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 0..=10, beside(150.0));
    run(&mut course, &mut alerts, 11..=20, None);
    run(&mut course, &mut alerts, 21..=21, beside(5.0));
    assert_eq!(condition(&alerts), Some(Condition::Unknown));
    // Off again when the position returns: it is said at once.
    run(&mut course, &mut alerts, 22..=30, None);
    run(&mut course, &mut alerts, 31..=31, beside(150.0));
    assert_eq!(condition(&alerts), Some(Condition::Active));
}

// SPEC-0143, criterion 16.
#[test]
fn applying_a_changed_limit_ends_it_at_once() {
    let (mut course, mut alerts) = limited(Some(100.0));
    run(&mut course, &mut alerts, 0..=10, beside(150.0));
    let mut wider = route();
    wider.data.points[1].leg.cross_track_limit = Some(500.0);
    wider.revision = 2;
    let from = Some(here(48.0, -4.0));
    course
        .apply_changes(&wider, from, &mut alerts, secs(11))
        .expect("applied");
    assert_eq!(condition(&alerts), Some(Condition::Ended));
}

// SPEC-0143, criterion 18.
#[test]
fn no_limit_and_an_arrived_course_raise_nothing() {
    for limit in [None, Some(0.0), Some(-1.0), Some(f64::NAN)] {
        let (mut course, mut alerts) = limited(limit);
        run(&mut course, &mut alerts, 0..=30, beside(150.0));
        assert_eq!(warning(&alerts), None, "{limit:?}");
    }
    let mut route = route();
    route.data.points[2].leg.cross_track_limit = Some(100.0);
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let from = Some(here(48.1, -4.0));
    course
        .follow(&route, false, 2, from, &mut alerts, secs(0))
        .expect("followed");
    run(&mut course, &mut alerts, 1..=1, fix(here(48.1, -3.9)));
    let far = fix(here(48.2, -3.9));
    run(&mut course, &mut alerts, 2..=40, far);
    assert_eq!(warning(&alerts), None);
}
