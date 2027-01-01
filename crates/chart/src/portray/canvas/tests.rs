//! Tests of the picture in memory (SPEC-0270, criteria 6 and 7).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss, clippy::float_cmp)]

use super::{At, Canvas, dashes, distance, inside, span};

const BLACK: [u8; 3] = [0, 0, 0];
const INK: [u8; 3] = [200, 100, 50];

fn middle(x: usize, y: usize) -> At {
    (x as f64 + 0.5, y as f64 + 0.5)
}

fn at(canvas: &Canvas, x: usize, y: usize) -> [u8; 3] {
    canvas.pixels[y * canvas.width + x]
}

fn mixed(cover: f64) -> [u8; 3] {
    INK.map(|over| (f64::from(over) * cover).round() as u8)
}

/// SPEC-0270, criterion 6.
#[test]
fn a_span_has_the_pixels_whose_middles_are_in_it() {
    assert_eq!(span(0.0, 10.0, 20), 0..10);
    assert_eq!(span(1.6, 3.4, 20), 2..3);
    assert_eq!(span(1.4, 3.6, 20), 1..4);
    assert_eq!(span(-5.0, 100.0, 8), 0..8);
}

/// SPEC-0270, criterion 6.
#[test]
fn a_colour_covers_its_share_of_a_pixel() {
    let mut canvas = Canvas::new(3, 2, [100, 100, 100]);
    canvas.blend(1, 1, INK, 0.5);
    assert_eq!(at(&canvas, 1, 1), [150, 100, 75]);
    assert_eq!(at(&canvas, 0, 0), [100, 100, 100]);
    canvas.blend(0, 9, INK, 1.0);
}

/// Which side of the edge from `a` to `b` a position is.
fn side(a: At, b: At, p: At) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// SPEC-0270, criterion 6: exactly the pixels whose middles are inside, at any slope.
#[test]
fn a_fill_covers_the_pixels_inside() {
    let corners = [(2.31, 1.73), (27.87, 8.09), (9.23, 22.61)];
    let mut canvas = Canvas::new(32, 24, BLACK);
    canvas.fill(&[corners.to_vec()], INK, 1.0);
    for y in 0..24 {
        for x in 0..32 {
            let p = middle(x, y);
            let sides = [0, 1, 2].map(|i| side(corners[i], corners[(i + 1) % 3], p) > 0.0);
            let within = sides.iter().all(|&s| s == sides[0]);
            let expected = if within { INK } else { BLACK };
            assert_eq!(at(&canvas, x, y), expected, "{x},{y}");
        }
    }
}

/// SPEC-0270, criterion 6.
#[test]
fn a_hole_stays_open_and_a_part_off_the_picture_is_cut() {
    let ring = |from: f64, to: f64| vec![(from, from), (to, from), (to, to), (from, to)];
    let mut canvas = Canvas::new(10, 10, BLACK);
    canvas.fill(&[ring(-5.0, 8.0), ring(2.0, 5.0)], INK, 0.5);
    for y in 0..10 {
        for x in 0..10 {
            let hole = (2..5).contains(&x) && (2..5).contains(&y);
            let filled = x < 8 && y < 8 && !hole;
            let expected = if filled { mixed(0.5) } else { BLACK };
            assert_eq!(at(&canvas, x, y), expected, "{x},{y}");
        }
    }
}

/// The distance from a segment, worked out by cases.
fn away(p: At, a: At, b: At) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let dot = (p.0 - a.0) * dx + (p.1 - a.1) * dy;
    if dot <= 0.0 {
        (p.0 - a.0).hypot(p.1 - a.1)
    } else if dot >= dx * dx + dy * dy {
        (p.0 - b.0).hypot(p.1 - b.1)
    } else {
        side(a, b, p).abs() / dx.hypot(dy)
    }
}

/// SPEC-0270, criterion 6: every pixel has its cover once, also where segments join.
#[test]
fn a_stroke_covers_by_the_distance_from_the_line() {
    let line = [(4.2, 3.1), (19.7, 11.4), (8.3, 20.9)];
    for width in [1.0, 3.4] {
        let mut canvas = Canvas::new(26, 26, BLACK);
        canvas.stroke(&line, width, None, INK);
        for y in 0..26 {
            for x in 0..26 {
                let p = middle(x, y);
                let near = away(p, line[0], line[1]).min(away(p, line[1], line[2]));
                let cover = (width / 2.0 + 0.5 - near).clamp(0.0, 1.0);
                assert_eq!(at(&canvas, x, y), mixed(cover), "{x},{y} {width}");
            }
        }
    }
}

/// SPEC-0270, criterion 6.
#[test]
fn a_distance_is_to_the_nearest_of_the_segment() {
    assert_eq!(
        distance((5.0, 5.0), (1.0, 1.0), (1.0, 1.0)),
        32.0_f64.sqrt()
    );
    assert_eq!(distance((3.0, 6.0), (1.0, 1.0), (9.0, 1.0)), 5.0);
    assert_eq!(distance((12.0, 5.0), (1.0, 1.0), (9.0, 1.0)), 5.0);
}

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

/// SPEC-0270, criterion 6: the parts of a PNG.
#[test]
fn a_png_has_its_header_and_end() {
    let png = Canvas::new(3, 2, INK).png().unwrap();
    assert_eq!(&png[..16], b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
    assert_eq!(&png[16..29], [0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
    assert!(png.ends_with(b"\0\0\0\0IEND\xae\x42\x60\x82"));
}

/// SPEC-0273, criterion 3: a symbol's fill covers each pixel by the share inside.
#[test]
fn a_soft_fill_covers_by_share() {
    let mut canvas = Canvas::new(8, 8, BLACK);
    let square = vec![(1.5, 2.0), (5.25, 2.0), (5.25, 4.5), (1.5, 4.5)];
    canvas.fill_soft(&[square], INK, 1.0);
    let wide = [0.0, 0.5, 1.0, 1.0, 1.0, 0.25, 0.0, 0.0];
    let high = [0.0, 0.0, 1.0, 1.0, 0.5, 0.0, 0.0, 0.0];
    for (y, high) in high.into_iter().enumerate() {
        for (x, wide) in wide.into_iter().enumerate() {
            assert_eq!(at(&canvas, x, y), mixed(wide * high), "{x},{y}");
        }
    }
}

/// SPEC-0273, criterion 3: the share is right along slanted edges too.
#[test]
fn a_soft_fill_follows_slanted_edges() {
    let corners = [(2.31, 1.73), (27.87, 8.09), (9.23, 22.61)];
    let mut canvas = Canvas::new(32, 24, BLACK);
    canvas.fill_soft(&[corners.to_vec()], INK, 1.0);
    for y in 0..24 {
        for x in 0..32 {
            let mut share = 0.0;
            for row in 0..4 {
                let line = y as f64 + (f64::from(row) + 0.5) / 4.0;
                let mut ends: Vec<f64> = (0..3)
                    .map(|i| (corners[i], corners[(i + 1) % 3]))
                    .filter(|(a, b)| (a.1 > line) != (b.1 > line))
                    .map(|(a, b)| a.0 + (line - a.1) / (b.1 - a.1) * (b.0 - a.0))
                    .collect();
                ends.sort_by(f64::total_cmp);
                if let [from, to] = ends[..] {
                    share += (to.min(x as f64 + 1.0) - from.max(x as f64)).max(0.0) / 4.0;
                }
            }
            let got = at(&canvas, x, y);
            for (got, expected) in got.into_iter().zip(mixed(share)) {
                assert!(got.abs_diff(expected) <= 1, "{x},{y}: {got} {expected}");
            }
        }
    }
}
