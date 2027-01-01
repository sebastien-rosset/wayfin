//! The triangles made from the shapes of a picture (SPEC-0282, criteria 2 to 4 and 8).

use engine_api::{ChartPicture, PictureShape};

use super::{Mesh, Step, area, whole};

/// The corners of a picture of `shape` that is 100 pixels square, in its pixels.
fn corners(shape: PictureShape) -> Vec<(f64, f64)> {
    let mesh = Mesh::of(&ChartPicture {
        width: 100,
        height: 100,
        shapes: vec![shape],
        ..ChartPicture::default()
    });
    mesh.vertices
        .iter()
        .map(|v| {
            let (x, y) = (f64::from(v[0]), f64::from(v[1]));
            ((x + 1.0) * 50.0, (1.0 - y) * 50.0)
        })
        .collect()
}

fn stroke(from: (f64, f64), to: (f64, f64), width: f64) -> PictureShape {
    PictureShape::Stroke {
        segments: vec![[from, to]],
        width,
        colour: [0, 0, 0],
    }
}

#[track_caller]
fn assert_at(found: &[(f64, f64)], expected: &[(f64, f64)]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4,
            "{found:?} is not {expected:?}"
        );
    }
}

#[test]
fn a_stroke_is_as_wide_as_asked_across_its_direction() {
    // Along (3, 4) with half a width of 5, the side is (-4, 3).
    let found = corners(stroke((21.0, 32.0), (24.0, 36.0), 10.0));
    let (a, b, c, d) = ((17.0, 35.0), (20.0, 39.0), (28.0, 33.0), (25.0, 29.0));
    assert_at(&found[..6], &[a, b, c, a, c, d]);
}

#[test]
fn a_stroke_has_a_round_end_at_both_ends() {
    let found = corners(stroke((21.0, 32.0), (61.0, 32.0), 10.0));
    // Six corners of the line, then twelve triangles at each end.
    assert_eq!(found.len(), 6 + 2 * 36);
    for (end, at) in [(21.0, 32.0), (61.0, 32.0)].into_iter().enumerate() {
        let cap = &found[6 + end * 36..][..36];
        for (side, triangle) in cap.as_chunks::<3>().0.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let turn = |k: usize| {
                let angle = std::f64::consts::FRAC_PI_6 * k as f64;
                (at.0 + 5.0 * angle.cos(), at.1 + 5.0 * angle.sin())
            };
            assert_at(triangle, &[at, turn(side), turn(side + 1)]);
        }
    }
}

#[test]
fn a_stroke_of_no_length_is_a_dot() {
    let found = corners(stroke((50.0, 50.0), (50.0, 50.0), 4.0));
    assert_eq!(found.len(), 2 * 36);
    assert!(found.iter().all(|at| at.0.is_finite() && at.1.is_finite()));
}

#[test]
fn a_stroke_without_a_width_is_not_drawn() {
    for width in [0.0, -1.0, f64::NAN, f64::INFINITY, 1.0e6] {
        assert!(corners(stroke((1.0, 1.0), (9.0, 9.0), width)).is_empty());
    }
}

#[test]
fn a_ring_is_a_fan_and_a_box_over_it() {
    let shape = PictureShape::Fill {
        rings: vec![vec![(10.0, 20.0), (30.0, 20.0), (30.0, 50.0), (10.0, 20.0)]],
        colour: [0, 0, 0],
        cover: 1.0,
        soft: false,
    };
    let found = corners(shape.clone());
    let (a, b, c, d) = ((10.0, 20.0), (30.0, 20.0), (30.0, 50.0), (10.0, 50.0));
    // The closing point makes a triangle without an area, which is left out.
    assert_at(&found, &[a, b, c, a, b, c, a, c, d]);
    let steps = Mesh::of(&ChartPicture {
        width: 100,
        height: 100,
        shapes: vec![shape],
        ..ChartPicture::default()
    })
    .steps;
    assert_eq!(steps, [(Step::Stencil, 3), (Step::Cover, 9)]);
}

#[test]
fn the_area_of_a_triangle_is_twice_over_and_never_negative() {
    let (a, b, c) = ((1.0, 2.0), (4.0, 3.0), (2.0, 7.0));
    assert!((area(a, b, c) - 14.0).abs() < 1e-9);
    assert!((area(a, c, b) - 14.0).abs() < 1e-9);
}

#[test]
fn only_a_place_near_the_picture_is_drawn() {
    assert!(whole((1.0e6, -1.0e6)));
    for at in [
        (1.1e6, 0.0),
        (0.0, -1.1e6),
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
    ] {
        assert!(!whole(at), "{at:?}");
    }
}

#[test]
fn strokes_one_after_another_are_drawn_in_one_step() {
    let line = stroke((1.0, 1.0), (9.0, 1.0), 2.0);
    let mesh = Mesh::of(&ChartPicture {
        width: 100,
        height: 100,
        shapes: vec![line.clone(), line],
        ..ChartPicture::default()
    });
    assert_eq!(mesh.steps, [(Step::Paint, 156)]);
}

#[test]
fn a_segment_with_an_end_far_away_is_not_drawn() {
    for (from, to) in [((1.0, 1.0), (2.0e6, 1.0)), ((2.0e6, 1.0), (1.0, 1.0))] {
        assert!(corners(stroke(from, to, 2.0)).is_empty());
    }
}

/// SPEC-0289, criterion 7: texts that follow one another are written together, in their turn.
#[test]
fn texts_are_written_in_runs_between_the_shapes() {
    let text = PictureShape::Text {
        at: (1.0, 1.0),
        text: "a".to_owned(),
        size: 10.0,
        colour: [0; 3],
        across: engine_api::TextAcross::Start,
        down: engine_api::TextDown::Top,
        face: engine_api::TextFace::Regular,
        turn: 0.0,
    };
    let line = stroke((1.0, 1.0), (9.0, 1.0), 2.0);
    let mesh = Mesh::of(&ChartPicture {
        width: 100,
        height: 100,
        shapes: vec![text.clone(), text.clone(), line, text],
        ..ChartPicture::default()
    });
    assert_eq!(mesh.texts, [vec![0, 1], vec![3]]);
    assert_eq!(
        mesh.steps,
        [(Step::Text(0), 0), (Step::Paint, 78), (Step::Text(1), 78)]
    );
}
