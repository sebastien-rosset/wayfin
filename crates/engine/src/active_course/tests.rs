//! SPEC-0143, criterion 13.

#![allow(clippy::expect_used)]

use engine_api::{Position, SavedCourse};

use super::*;

/// A keeper that cannot write, and a course that it once saved.
fn stuck() -> (Keeper, Inputs) {
    let here = Position::from_degrees(48.0, 11.0).expect("a position");
    let course = SavedCourse {
        points: vec![engine_api::RoutePoint {
            position: here,
            name: "Mark".to_owned(),
            waypoint: None,
            leg: engine_api::Leg::default(),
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
