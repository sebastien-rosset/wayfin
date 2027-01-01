//! SPEC-0280, criteria 1 to 8. Needs a graphics adapter: on Linux, Mesa's software driver.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use chart_render::{RenderError, Renderer};
use engine_api::{ChartPicture, PictureShape};

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const RED: [u8; 3] = [200, 0, 0];

fn picture(shapes: Vec<PictureShape>) -> ChartPicture {
    ChartPicture {
        width: 64,
        height: 64,
        background: WHITE,
        shapes,
        ..ChartPicture::default()
    }
}

fn square(west: f64, north: f64, side: f64) -> Vec<(f64, f64)> {
    vec![
        (west, north),
        (west + side, north),
        (west + side, north + side),
        (west, north + side),
    ]
}

fn fill(rings: Vec<Vec<(f64, f64)>>, colour: [u8; 3], cover: f64) -> PictureShape {
    PictureShape::Fill {
        rings,
        colour,
        cover,
        soft: false,
    }
}

fn pixels(shapes: Vec<PictureShape>) -> impl Fn(usize, usize) -> [u8; 3] {
    let rgb = Renderer::new().unwrap().pixels(&picture(shapes)).unwrap();
    assert_eq!(rgb.len(), 64 * 64);
    move |x, y| rgb[y * 64 + x]
}

/// SPEC-0280, criteria 1 and 2.
#[test]
fn a_fill_takes_the_places_inside_an_odd_number_of_rings() {
    let at = pixels(vec![fill(
        vec![square(8.0, 8.0, 40.0), square(20.0, 20.0, 16.0)],
        RED,
        1.0,
    )]);
    assert_eq!(at(2, 2), WHITE);
    assert_eq!(at(12, 12), RED);
    assert_eq!(at(28, 28), WHITE);
    assert_eq!(at(44, 44), RED);
    assert_eq!(at(60, 60), WHITE);
    let half = pixels(vec![fill(vec![square(8.0, 8.0, 40.0)], BLACK, 0.5)]);
    assert!((126..=129).contains(&half(20, 20)[0]), "{:?}", half(20, 20));
}

/// SPEC-0280, criterion 2: a ring that is not convex.
#[test]
fn a_ring_that_turns_in_is_filled_inside_only() {
    let arrow = vec![(8.0, 8.0), (56.0, 8.0), (32.0, 24.0), (8.0, 56.0)];
    let at = pixels(vec![fill(vec![arrow], RED, 1.0)]);
    assert_eq!(at(12, 20), RED);
    assert_eq!(at(40, 40), WHITE);
}

/// SPEC-0280, criterion 3.
#[test]
fn fills_that_share_an_edge_leave_no_seam() {
    let left = vec![(8.0, 8.0), (29.3, 8.0), (35.7, 56.0), (8.0, 56.0)];
    let right = vec![(29.3, 8.0), (56.0, 8.0), (56.0, 56.0), (35.7, 56.0)];
    let at = pixels(vec![
        fill(vec![left], RED, 1.0),
        fill(vec![right], RED, 1.0),
    ]);
    for y in 10..54 {
        for x in 10..54 {
            assert_eq!(at(x, y), RED, "{x} {y}");
        }
    }
}

/// SPEC-0280, criteria 4 and 5.
#[test]
fn a_stroke_has_its_width_and_lies_over_what_came_before() {
    let at = pixels(vec![
        fill(vec![square(0.0, 0.0, 64.0)], RED, 1.0),
        PictureShape::Stroke {
            segments: vec![[(16.0, 32.0), (48.0, 32.0)]],
            width: 8.0,
            colour: BLACK,
        },
    ]);
    assert_eq!(at(32, 29), BLACK);
    assert_eq!(at(32, 34), BLACK);
    assert_eq!(at(32, 38), RED);
    assert_eq!(at(32, 25), RED);
    // The round end reaches past the end of the segment.
    assert_eq!(at(50, 32), BLACK);
    assert_eq!(at(55, 32), RED);
}

/// SPEC-0280, criteria 7 and 8.
#[test]
fn a_size_out_of_range_is_refused_and_no_number_panics() {
    let renderer = Renderer::new().unwrap();
    for (width, height) in [(0, 8), (8, 0), (4097, 8), (8, 4097)] {
        let mut wrong = picture(Vec::new());
        (wrong.width, wrong.height) = (width, height);
        assert!(
            matches!(renderer.pixels(&wrong), Err(RenderError::Size)),
            "{width} {height}"
        );
    }
    let bad = vec![(f64::NAN, 0.0), (f64::INFINITY, 5.0), (1e300, -1e300)];
    renderer
        .pixels(&picture(vec![
            fill(vec![bad.clone(), Vec::new()], RED, f64::NAN),
            fill(Vec::new(), RED, 1.0),
            PictureShape::Stroke {
                segments: vec![[bad[0], bad[1]], [bad[2], bad[2]]],
                width: f64::NAN,
                colour: RED,
            },
        ]))
        .unwrap();
}

/// SPEC-0280, criterion 1: the PNG holds the picture.
#[test]
fn the_picture_is_written_as_png() {
    let png = Renderer::new().unwrap().png(&picture(Vec::new())).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(&png[16..24], &[0, 0, 0, 64, 0, 0, 0, 64]);
}

/// SPEC-0280, criterion 2: rings as charts and symbols write them, closed by their first point
/// again or with a point twice.
#[test]
fn a_ring_that_repeats_a_point_is_filled() {
    let (a, b, c, d) = ((8.0, 48.0), (16.0, 16.0), (56.0, 16.0), (48.0, 48.0));
    for ring in [
        vec![a, b, c, d, a],
        vec![a, b, c, d, d],
        vec![a, a, b, c, d],
        vec![a, b, c, d, a, a],
    ] {
        let at = pixels(vec![fill(vec![ring.clone()], RED, 1.0)]);
        assert_eq!(at(32, 32), RED, "{ring:?}");
        assert_eq!(at(4, 4), WHITE, "{ring:?}");
    }
    let at = pixels(vec![fill(vec![vec![a, b, c, d], vec![a, a, a]], RED, 1.0)]);
    assert_eq!(at(32, 32), RED);
}

/// SPEC-0280, criterion 1: a width whose rows are padded on the way back.
#[test]
fn a_wide_picture_keeps_its_rows() {
    let mut wide = picture(vec![fill(vec![square(298.0, 1.0, 2.0)], RED, 1.0)]);
    (wide.width, wide.height) = (301, 3);
    let rgb = Renderer::new().unwrap().pixels(&wide).unwrap();
    assert_eq!(rgb.len(), 301 * 3);
    let red: Vec<usize> = (0..rgb.len()).filter(|at| rgb[*at] == RED).collect();
    assert_eq!(red, [599, 600, 900, 901]);
}

/// SPEC-0280, criterion 5: more triangles than one buffer holds.
#[test]
fn a_picture_of_very_many_shapes_is_drawn_whole() {
    let dot = |x: f64, colour| PictureShape::Stroke {
        segments: vec![[(x, 8.0), (x, 8.0)]],
        width: 6.0,
        colour,
    };
    // A dot is 72 corners, so this runs into a second buffer in the middle of a run.
    let mut shapes = vec![dot(8.0, RED)];
    shapes.extend((0..42_000).map(|_| dot(32.0, BLACK)));
    shapes.push(dot(56.0, RED));
    let at = pixels(shapes);
    assert_eq!(at(8, 8), RED);
    assert_eq!(at(32, 8), BLACK);
    assert_eq!(at(56, 8), RED);
}

/// SPEC-0280, criteria 6 and 7.
#[test]
fn a_refusal_says_why() {
    for (error, why) in [
        (
            RenderError::NoAdapter("none".into()),
            "no graphics adapter to draw with: none",
        ),
        (RenderError::Size, "the picture's size is out of range"),
        (RenderError::Device("lost".into()), "drawing failed: lost"),
    ] {
        assert_eq!(error.to_string(), why);
    }
}

/// SPEC-0280, criterion 1.
#[test]
fn a_picture_of_nothing_is_its_background() {
    let mut empty = picture(Vec::new());
    empty.background = [10, 120, 230];
    let rgb = Renderer::new().unwrap().pixels(&empty).unwrap();
    assert!(rgb.iter().all(|at| *at == [10, 120, 230]));
}
