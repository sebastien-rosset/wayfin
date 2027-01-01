//! SPEC-0282, criteria 1 to 8. Needs a graphics adapter: on Linux, Mesa's software driver.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use chart_render::{RenderError, Renderer};
use engine_api::{ChartPicture, PictureShape, TextAcross, TextDown, TextFace};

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

/// SPEC-0282, criteria 1 and 2.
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

/// SPEC-0282, criterion 2: a ring that is not convex.
#[test]
fn a_ring_that_turns_in_is_filled_inside_only() {
    let arrow = vec![(8.0, 8.0), (56.0, 8.0), (32.0, 24.0), (8.0, 56.0)];
    let at = pixels(vec![fill(vec![arrow], RED, 1.0)]);
    assert_eq!(at(12, 20), RED);
    assert_eq!(at(40, 40), WHITE);
}

/// SPEC-0282, criterion 3.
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

/// SPEC-0282, criteria 4 and 5.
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

/// SPEC-0282, criteria 7 and 8.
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

/// SPEC-0282, criterion 1: the PNG holds the picture.
#[test]
fn the_picture_is_written_as_png() {
    let png = Renderer::new().unwrap().png(&picture(Vec::new())).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(&png[16..24], &[0, 0, 0, 64, 0, 0, 0, 64]);
}

/// SPEC-0282, criterion 2: rings as charts and symbols write them, closed by their first point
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

/// SPEC-0282, criterion 1: a width whose rows are padded on the way back.
#[test]
fn a_wide_picture_keeps_its_rows() {
    let mut wide = picture(vec![fill(vec![square(298.0, 1.0, 2.0)], RED, 1.0)]);
    (wide.width, wide.height) = (301, 3);
    let rgb = Renderer::new().unwrap().pixels(&wide).unwrap();
    assert_eq!(rgb.len(), 301 * 3);
    let red: Vec<usize> = (0..rgb.len()).filter(|at| rgb[*at] == RED).collect();
    assert_eq!(red, [599, 600, 900, 901]);
}

/// SPEC-0282, criterion 5: more triangles than one buffer holds.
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

/// SPEC-0282, criteria 6 and 7.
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

/// SPEC-0282, criterion 1.
#[test]
fn a_picture_of_nothing_is_its_background() {
    let mut empty = picture(Vec::new());
    empty.background = [10, 120, 230];
    let rgb = Renderer::new().unwrap().pixels(&empty).unwrap();
    assert!(rgb.iter().all(|at| *at == [10, 120, 230]));
}

fn word(text: &str, across: TextAcross, down: TextDown, colour: [u8; 3]) -> PictureShape {
    PictureShape::Text {
        at: (32.0, 32.0),
        text: text.to_owned(),
        size: 20.0,
        colour,
        across,
        down,
        face: TextFace::Regular,
        turn: 0.0,
    }
}

/// The box of the pixels that are not white: west, north, east and south.
fn inked(shape: PictureShape) -> [usize; 4] {
    let at = pixels(vec![shape]);
    let mut found = [64, 64, 0, 0];
    for y in 0..64 {
        for x in (0..64).filter(|&x| at(x, y) != WHITE) {
            let [west, north, east, south] = found;
            found = [west.min(x), north.min(y), east.max(x), south.max(y)];
        }
    }
    found
}

/// SPEC-0289, criteria 7 and 8.
#[test]
fn a_text_lies_on_the_side_of_its_place_that_it_is_aligned_to() {
    let [west, north, east, south] = inked(word("HH", TextAcross::Start, TextDown::Bottom, BLACK));
    assert!(
        west >= 31 && east > 45 && north < 25 && south <= 32,
        "{west} {north} {east} {south}"
    );
    let [west, north, east, south] = inked(word("HH", TextAcross::End, TextDown::Top, BLACK));
    assert!(
        east <= 32 && west < 19 && north >= 31 && south > 39,
        "{west} {north} {east} {south}"
    );
    let [west, north, east, south] = inked(word("HH", TextAcross::Centre, TextDown::Centre, BLACK));
    assert!(west < 25 && east > 39, "{west} {east}");
    assert!(
        north < 30 && south > 34 && north > 20 && south < 44,
        "{north} {south}"
    );
}

/// SPEC-0289, criterion 7.
#[test]
fn a_text_has_its_colour_and_its_turn() {
    let text = || word("HHHH", TextAcross::Centre, TextDown::Centre, RED);
    let dark = pixels(vec![fill(vec![square(0.0, 0.0, 64.0)], BLACK, 1.0), text()]);
    assert!((0..64).any(|x| (0..64).any(|y| dark(x, y) == RED)));
    let covered = inked_over(vec![text(), fill(vec![square(0.0, 0.0, 64.0)], BLACK, 1.0)]);
    assert!(covered);
    // Between two texts, a shape hides the first alone.
    let second = word("H", TextAcross::Start, TextDown::Top, BLACK);
    let at = pixels(vec![
        text(),
        fill(vec![square(0.0, 0.0, 64.0)], WHITE, 1.0),
        second,
    ]);
    assert!((0..64).all(|x| (0..64).all(|y| at(x, y) != RED)));
    assert!((32..64).any(|x| (32..64).any(|y| at(x, y) == BLACK)));
}

/// Whether the whole picture is black.
fn inked_over(shapes: Vec<PictureShape>) -> bool {
    let at = pixels(shapes);
    (0..64).all(|x| (0..64).all(|y| at(x, y) == BLACK))
}

/// SPEC-0298, criterion 2.
#[test]
fn each_face_has_letters_of_its_own() {
    let drawn = |wanted| {
        let mut shape = word("Rock", TextAcross::Centre, TextDown::Centre, BLACK);
        if let PictureShape::Text { face, .. } = &mut shape {
            *face = wanted;
        }
        let at = pixels(vec![shape]);
        (0..64)
            .flat_map(|y| (0..64).map(move |x| (x, y)))
            .map(|(x, y)| at(x, y))
            .collect::<Vec<_>>()
    };
    let faces = [TextFace::Regular, TextFace::Italic, TextFace::Light].map(drawn);
    assert_ne!(faces[0], faces[1]);
    assert_ne!(faces[0], faces[2]);
    assert_ne!(faces[1], faces[2]);
}

/// SPEC-0289, criterion 9.
#[test]
fn no_number_of_a_text_panics() {
    for (at, size) in [
        ((f64::NAN, 1.0), 12.0),
        ((1e300, -1e300), 12.0),
        ((1.0, 1.0), f64::INFINITY),
        ((1.0, 1.0), -4.0),
        ((1.0, 1.0), 1e12),
        ((1.0, 1.0), 0.0),
    ] {
        let mut shape = word(
            "a\nb\u{0}\u{10ffff}",
            TextAcross::Start,
            TextDown::Top,
            BLACK,
        );
        if let PictureShape::Text {
            at: place,
            size: big,
            ..
        } = &mut shape
        {
            (*place, *big) = (at, size);
        }
        let _ = pixels(vec![shape]);
    }
}

/// SPEC-0284, criterion 6.
#[test]
fn a_pattern_is_drawn_inside_its_rings_alone() {
    let block = vec![(-4.0, -4.0), (4.0, -4.0), (4.0, 4.0), (-4.0, 4.0)];
    let at = pixels(vec![
        PictureShape::Pattern {
            rings: vec![square(0.0, 0.0, 32.0)],
            tile: vec![
                fill(vec![block], BLACK, 1.0),
                PictureShape::Stroke {
                    segments: vec![[(-6.0, 6.0), (6.0, 6.0)]],
                    width: 2.0,
                    colour: RED,
                },
            ],
            places: vec![(8.0, 8.0), (32.0, 8.0), (56.0, 56.0), (f64::NAN, 1.0)],
        },
        fill(vec![square(40.0, 0.0, 8.0)], RED, 1.0),
    ]);
    assert_eq!(at(8, 8), BLACK);
    assert_eq!(at(8, 14), RED);
    assert_eq!(at(16, 8), WHITE);
    // The repeat on the edge is cut there, and the one outside is not drawn.
    assert_eq!(at(30, 8), BLACK);
    assert_eq!(at(34, 8), WHITE);
    assert_eq!(at(34, 14), WHITE);
    assert_eq!(at(56, 56), WHITE);
    assert_eq!(at(44, 4), RED);
}

/// SPEC-0298, criterion 4.
#[test]
fn a_turned_text_runs_the_way_it_is_turned() {
    // The box of what is drawn: west, north, east, south.
    let turned = |turn| {
        let text = PictureShape::Text {
            at: (32.0, 32.0),
            text: "HHHH".to_owned(),
            size: 10.0,
            colour: BLACK,
            across: TextAcross::Start,
            down: TextDown::Centre,
            face: TextFace::Regular,
            turn,
        };
        inked(text)
    };
    let [west, north, east, south] = turned(0.0);
    assert!(east - west > 2 * (south - north) && west >= 31);
    // A quarter turn clockwise runs down from the place.
    let [west, north, east, south] = turned(90.0);
    assert!(south - north > 2 * (east - west) && north >= 31, "{north}");
    // Half a turn runs to the left.
    let [west, north, east, south] = turned(180.0);
    assert!(east - west > 2 * (south - north) && east <= 33, "{east}");
}

/// SPEC-0290, criterion 7.
#[test]
fn a_picture_is_drawn_into_a_texture_of_a_device_it_is_given() {
    let renderer = Renderer::new().unwrap();
    let (device, queue) = renderer.device();
    let shared = Renderer::with_device(device.clone(), queue.clone());
    let picture = picture(vec![fill(vec![square(8.0, 8.0, 40.0)], RED, 1.0)]);
    let texture = shared.texture(&picture).unwrap();
    assert_eq!((texture.width(), texture.height()), (64, 64));
    assert!(
        texture
            .usage()
            .contains(wgpu::TextureUsages::TEXTURE_BINDING)
    );
    assert_eq!(shared.pixels(&picture).unwrap()[20 * 64 + 20], RED);
}
