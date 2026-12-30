//! SPEC-0143, criterion 13.

#![allow(clippy::expect_used)]

use engine_api::{Position, SavedCourse};

use super::*;

/// A keeper that cannot write, and a course that it once saved.
fn stuck() -> (Keeper, Inputs) {
    let here = Position::from_degrees(48.0, 11.0).expect("a position");
    let course = SavedCourse {
        points: vec![engine_api::RoutePoint {
            extras: Default::default(),
            position: here,
            name: "Mark".to_owned(),
            waypoint: None,
            leg: engine_api::Leg::default(),
            margins: None,
        }],
        route: None,
        index: 0,
        leg_start: here,
        arrived: false,
        short: false,
        held: false,
    };
    let mut inputs = Inputs::start(&[]);
    let restored = course.clone();
    inputs.navigate(|navigator, _, _, _| navigator.restore(Some(restored)));
    let keeper = Keeper {
        data: std::env::temp_dir().join("no-such-directory/for-the-course"),
        library: None,
        kept: Some(course),
        failed: false,
        said: false,
        said_of_track: false,
        row: None,
        said_of_retime: false,
    };
    (keeper, inputs)
}

#[test]
fn a_course_is_stopped_even_when_that_cannot_be_saved() {
    let (mut keeper, mut inputs) = stuck();
    let done = keeper.act(CourseOp::Stop, &mut inputs);
    assert!(matches!(done, Err(CourseRefused::NotSaved(_))), "{done:?}");
    assert_eq!(inputs.course().0, None);
}

// SPEC-0166, criterion 10.
#[test]
fn a_track_that_cannot_be_saved_is_said_once() {
    let (mut keeper, _) = stuck();
    let point = engine_api::LoggedPoint {
        position: engine_api::Position::from_degrees(48.0, -4.0).expect("a position"),
        time: None,
    };
    let said = keeper.log_point(&point, true).expect("said");
    assert!(said.starts_with("the track is not saved"), "{said}");
    assert_eq!(keeper.log_point(&point, false), None);
}
