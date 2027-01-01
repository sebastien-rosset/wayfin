//! SPEC-0299: which cell is seen at a scale, and where it is enlarged.
//!
//! The pictures here are about 1:4,207,000: 100 pixels a degree at the equator.

use engine_api::{Palette, PictureShape};

use super::{Made, Painted, colour_at, colours, depth_area, land, made, request, square};
use crate::model::{Class, Value, Values};
use crate::pieces::Topology;
use crate::portray::{Sheet, draw_cells};
use crate::query::Stored;

fn coverage(west: f64, east: f64) -> Made {
    let values = Values {
        coverage_category: Value::Given(1),
        ..Values::default()
    };
    made(Class::Coverage, "DataCoverage", square(west, east), values)
}

/// A cell of one square of land or of deep water, which covers it.
fn cell(west: f64, deep: bool) -> [Made; 2] {
    let chart = if deep {
        depth_area(west, 30.0, 40.0)
    } else {
        land(west)
    };
    [coverage(west, west + 1.0), chart]
}

/// A picture of four degrees of the cells: name, scale and features.
fn picture(cells: &[(&str, Option<u32>, &[Made])]) -> Painted {
    let stored: Vec<Vec<Stored<'_>>> = cells
        .iter()
        .map(|&(cell, _, features)| {
            features
                .iter()
                .enumerate()
                .map(|(place, one)| Stored {
                    cell,
                    place,
                    class: one.class,
                    record: &one.record,
                    pieces: &one.pieces,
                })
                .collect()
        })
        .collect();
    let topology = Topology::default();
    let sheets: Vec<_> = cells
        .iter()
        .zip(&stored)
        .map(|(&(cell, scale, _), features)| Sheet {
            cell,
            scale,
            features,
            topology: &topology,
        })
        .collect();
    let request = request();
    draw_cells(&sheets, &request, request.at, None)
        .map(Painted::of)
        .unwrap()
}

/// The western and eastern edge of each patterned area, in pixels.
fn patterned(picture: &Painted) -> Vec<(i64, i64)> {
    picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Pattern { rings, .. } => {
                let across = || rings.iter().flatten().map(|at| at.0.round());
                #[allow(clippy::cast_possible_truncation)]
                let edges = (
                    across().fold(f64::MAX, f64::min) as i64,
                    across().fold(f64::MIN, f64::max) as i64,
                );
                Some(edges)
            }
            _ => None,
        })
        .collect()
}

/// SPEC-0299, criterion 1.
#[test]
fn the_picture_says_how_far_the_chart_at_its_middle_is_enlarged() {
    // The middle of the picture is at 2° east.
    let middle = cell(1.5, false);
    let enlarged = |scale| picture(&[("A", scale, &middle)]).overscale;
    let factor = enlarged(Some(8_414_000)).unwrap();
    assert!((factor - 2.0).abs() < 0.01, "{factor}");
    assert_eq!(enlarged(Some(4_000_000)), None);
    assert_eq!(enlarged(None), None);
    let aside = cell(0.0, false);
    assert_eq!(picture(&[("A", Some(8_414_000), &aside)]).overscale, None);
}

/// SPEC-0299, criterion 2.
#[test]
fn a_coarser_cell_that_fills_in_is_patterned() {
    let coarse = [coverage(0.0, 2.0), land(0.0), land(1.0)];
    let fine = cell(0.0, true);
    let picture = picture(&[
        ("COARSE", Some(10_000_000), &coarse),
        ("FINE", Some(3_000_000), &fine),
    ]);
    // Drawn under the finer cell, which clears its own square of it.
    assert_eq!(patterned(&picture), [(0, 200)]);
    let cleared = picture.shapes.iter().position(
        |shape| matches!(shape, PictureShape::Fill { colour, .. } if *colour == picture.background),
    );
    let patterned_at = picture
        .shapes
        .iter()
        .position(|shape| matches!(shape, PictureShape::Pattern { .. }));
    assert!(patterned_at < cleared);
    assert_eq!(picture.left_out.get("AreaFillReference"), None);
}

/// SPEC-0299, criteria 2 and 3.
#[test]
fn a_cell_that_is_not_much_enlarged_or_has_no_finer_one_is_not_patterned() {
    let coarse = cell(1.0, false);
    let fine = cell(0.0, true);
    let near = picture(&[
        ("COARSE", Some(6_000_000), &coarse),
        ("FINE", Some(3_000_000), &fine),
    ]);
    assert_eq!(patterned(&near), []);
    let one_scale = picture(&[
        ("A", Some(20_000_000), &coarse),
        ("B", Some(20_000_000), &fine),
    ]);
    assert_eq!(patterned(&one_scale), []);
}

/// The colour of the square that both cells cover: the finer is deep water, the coarser land.
fn seen(coarse: u32, fine: u32) -> bool {
    let land = cell(0.0, false);
    let water = cell(0.0, true);
    let picture = picture(&[("C", Some(coarse), &land), ("F", Some(fine), &water)]);
    colour_at(&picture, 0) == colours(Palette::Day).0["DEPDW"]
}

/// SPEC-0299, criterion 4.
#[test]
fn a_cell_that_suits_the_scale_is_seen_over_one_that_does_not() {
    // Both suit: the finer.
    assert!(seen(4_000_000, 1_100_000));
    // Too detailed for the scale: the coarser.
    assert!(!seen(4_000_000, 200_000));
    // Too coarse for it: the finer.
    assert!(seen(20_000_000, 2_000_000));
}

/// SPEC-0299, criterion 5.
#[test]
fn of_cells_that_do_not_suit_the_nearest_is_seen() {
    assert!(!seen(800_000, 200_000));
    assert!(seen(100_000_000, 800_000));
    let water = cell(0.0, true);
    let alone = picture(&[("F", Some(12_000), &water)]);
    assert_eq!(colour_at(&alone, 0), colours(Palette::Day).0["DEPDW"]);
}

/// The strokes in the colour of the scale boundary.
fn boundaries(coarse: u32, fine: u32) -> usize {
    let wide = [coverage(0.0, 2.0), land(0.0), land(1.0)];
    let within = cell(0.0, true);
    let picture = picture(&[("C", Some(coarse), &wide), ("F", Some(fine), &within)]);
    let grey = colours(Palette::Day).0["CHGRD"];
    picture
        .shapes
        .iter()
        .filter(|shape| matches!(shape, PictureShape::Stroke { colour, .. } if *colour == grey))
        .count()
}

/// SPEC-0299, criterion 6.
#[test]
fn a_great_jump_of_scale_is_bounded_by_a_line() {
    // More than three steps of the scale list between them, the finer on top.
    assert!(boundaries(100_000_000, 600_000) > 0);
    // Three steps, and none.
    assert_eq!(boundaries(100_000_000, 800_000), 0);
    assert_eq!(boundaries(4_000_000, 3_000_000), 0);
}
