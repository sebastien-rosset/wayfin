//! Tests of how lines are cut into the segments that are drawn (SPEC-0270, criterion 7).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::float_cmp)]

use super::{Canvas, dashes, inside};

/// SPEC-0270, criterion 7.
#[test]
fn a_segment_is_cut_to_the_picture() {
    let size = (10, 10);
    assert_eq!(inside((1.0, 1.0), (5.0, 5.0), size, 1.0), Some((0.0, 1.0)));
    assert_eq!(
        inside((-11.0, 5.0), (29.0, 5.0), size, 1.0),
        Some((0.25, 0.55))
    );
    assert_eq!(
        inside((5.0, -11.0), (5.0, 29.0), size, 1.0),
        Some((0.25, 0.55))
    );
    assert_eq!(
        inside((29.0, 5.0), (-11.0, 5.0), size, 1.0),
        Some((0.45, 0.75))
    );
    assert_eq!(inside((-20.0, 5.0), (-10.0, 5.0), size, 1.0), None);
    assert_eq!(inside((20.0, 0.0), (20.0, 9.0), size, 1.0), None);
    assert_eq!(inside((0.0, -20.0), (9.0, -20.0), size, 1.0), None);
    // On the very edge of the reach.
    assert!(inside((-1.0, 0.0), (-1.0, 9.0), size, 1.0).is_some());
    assert!(inside((11.0, 0.0), (11.0, 9.0), size, 1.0).is_some());
    assert_eq!(
        inside((-11.0, 5.0), (-1.0, 5.0), size, 1.0),
        Some((1.0, 1.0))
    );
}

/// SPEC-0270, criteria 6 and 7.
#[test]
fn dashes_run_from_the_start_of_the_line_through_its_corners() {
    let size = (30, 10);
    let dash = Some((4.0, 10.0));
    let along = |from: f64, to: f64| ((from, 5.0), (to, 5.0));
    assert_eq!(
        dashes(&[(0.0, 5.0), (30.0, 5.0)], dash, size, 1.0),
        [along(0.0, 4.0), along(10.0, 14.0), along(20.0, 24.0)]
    );
    assert_eq!(
        dashes(&[(0.0, 5.0), (12.0, 5.0), (30.0, 5.0)], dash, size, 1.0),
        [
            along(0.0, 4.0),
            along(10.0, 12.0),
            along(12.0, 14.0),
            along(20.0, 24.0)
        ]
    );
    // Starting off the picture: the dashes stay where they would be.
    let from_outside = dashes(&[(-25.0, 5.0), (30.0, 5.0)], dash, size, 1.0);
    let starts: Vec<f64> = from_outside.iter().map(|d| d.0.0.round()).collect();
    assert_eq!(starts, [5.0, 15.0, 25.0]);
    // A segment that passes by still counts its length.
    let after = dashes(&[(0.0, 50.0), (13.0, 50.0), (13.0, 5.0)], dash, size, 1.0);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!((after[0].0.1 - 11.0).abs() < 1e-9 && (after[0].1.1 - 9.0).abs() < 1e-9);
}

/// SPEC-0270, criterion 7: a dash that cannot be stepped is drawn solid.
#[test]
fn a_dash_without_length_is_solid() {
    let line = [(1.0, 5.0), (9.0, 5.0)];
    let whole = [(line[0], line[1])];
    for dash in [(0.0, 10.0), (4.0, 0.5)] {
        assert_eq!(dashes(&line, Some(dash), (30, 10), 1.0), whole);
    }
}

/// SPEC-0270, criterion 7: a line just past the edge is kept while its width reaches the picture.
#[test]
fn a_line_is_kept_while_its_width_reaches_the_picture() {
    let kept = |x: f64| {
        let mut canvas = Canvas::new(10, 10, [0; 3]);
        canvas.stroke(&[(x, 1.0), (x, 9.0)], 4.0, None, [0; 3]);
        canvas.shapes.len()
    };
    assert_eq!(kept(-2.4), 1);
    assert_eq!(kept(-2.6), 0);
}

/// SPEC-0289, criterion 9: a text is held while it could reach the picture.
#[test]
fn a_text_is_kept_while_it_could_reach_the_picture() {
    let kept = |at: (f64, f64)| {
        let mut canvas = Canvas::new(100, 50, [0; 3]);
        // Three characters of 10 pixels reach 30 pixels.
        canvas.text(engine_api::PictureShape::Text {
            at,
            text: "abc".to_owned(),
            size: 10.0,
            colour: [0; 3],
            across: engine_api::TextAcross::Start,
            down: engine_api::TextDown::Top,
            face: engine_api::TextFace::Regular,
            turn: 0.0,
        });
        canvas.shapes.len() == 1
    };
    for at in [(-30.0, 25.0), (130.0, 25.0), (50.0, -30.0), (50.0, 80.0)] {
        assert!(kept(at), "{at:?}");
    }
    for at in [(-31.0, 25.0), (131.0, 25.0), (50.0, -31.0), (50.0, 81.0)] {
        assert!(!kept(at), "{at:?}");
    }
}
