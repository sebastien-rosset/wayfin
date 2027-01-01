//! SPEC-0273, criteria 3 and 6: symbols in a picture.

use engine_api::Palette;

use super::{Made, colours, depth_area, drawn, land, made, point, request, rows, rules_of};
use crate::model::{Class, Values};
use crate::pieces::Shape;

/// A sounding of 3 m in the middle of the first square.
fn sounding() -> Made {
    let shape = Shape::Soundings(vec![(point(0.5, 0.5), 3.0)]);
    made(Class::Soundings, "Sounding", shape, Values::default())
}

/// The pixels that the second picture changes, as columns and rows.
fn changed(features: [&[Made]; 2], palette: Palette) -> Vec<(usize, usize)> {
    let mut request = request();
    request.palette = palette;
    let [before, after] = features.map(|features| rows(&drawn(features, &request).unwrap()));
    let across = 400 * 3 + 1;
    (0..before.len() / across)
        .flat_map(|y| (0..400).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let at = y * across + 1 + x * 3;
            before[at..at + 3] != after[at..at + 3]
        })
        .collect()
}

/// SPEC-0273, criterion 3.
#[test]
fn a_depth_number_is_drawn_at_its_sounding() {
    let without = [depth_area(0.0, 0.0, 10.0)];
    let with = [depth_area(0.0, 0.0, 10.0), sounding()];
    let pixels = changed([&without, &with], Palette::Day);
    assert!(pixels.len() > 10, "{pixels:?}");
    // A digit of a few millimetres about the middle.
    assert!(
        pixels
            .iter()
            .all(|&(x, y)| (35..65).contains(&x) && (35..65).contains(&y)),
        "{pixels:?}"
    );
    let picture = drawn(&with, &request()).unwrap();
    assert!(!picture.left_out.contains_key("PointInstruction"));
    assert_eq!(picture.features_drawn, 2);
    // The colour of a depth shallower than the safety depth.
    let black = colours(Palette::Day).0["SNDG2"];
    assert!(rows(&picture).windows(3).any(|rgb| rgb == black));
}

/// SPEC-0273, criterion 6.
#[test]
fn a_symbol_that_is_not_in_the_catalogue_is_counted_and_nothing_else_is_read() {
    for name in ["NOSUCH01", "../Symbols/SOUNDG13", "/etc/hostname"] {
        let body = format!(
            "for _, id in ipairs(HostGetFeatureIDs()) do \
             HostPortrayalEmit(id, 'PointInstruction:{name}', '') end"
        );
        let directory = rules_of(&body);
        let mut request = request();
        request.catalogue.clone_from(&directory);
        let picture = drawn(&[land(0.0)], &request).unwrap();
        assert_eq!(picture.left_out["PointInstruction"], 1, "{name}");
        std::fs::remove_dir_all(directory).unwrap();
    }
}
