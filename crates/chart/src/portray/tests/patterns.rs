//! SPEC-0284. The picture of these tests is 100 pixels a degree.

use engine_api::{Area, ChartLayer, ChartPictureRequest, Palette, PictureShape};

use super::{Made, colours, drawn, made, pixel, request, rules_of, square};
use crate::model::{Class, Values};

const LATTICE: &str = "<symbolFill><areaCRS>GlobalGeometry</areaCRS>\
    <symbol reference=\"BLOCK\"/><v1><x>5</x><y>0</y></v1><v2><x>0</x><y>5</y></v2></symbolFill>";
/// A square of 2 mm about the pivot.
const BLOCK: &str =
    "<svg><rect class=\"fCHBLK\" x=\"-1\" y=\"-1\" width=\"2\" height=\"2\"/></svg>";

/// A picture of a square from 1° to 2° east that has the instructions.
fn picture(instructions: &str, fill: &str, hidden: &[ChartLayer]) -> super::Painted {
    of(instructions, fill, (1.0, 2.0), |request| {
        request.hidden = hidden.to_vec()
    })
}

/// As [`picture`], with the square from `span.0` to `span.1` degrees east and what is asked.
fn of(
    instructions: &str,
    fill: &str,
    span: (f64, f64),
    ask: impl FnOnce(&mut ChartPictureRequest),
) -> super::Painted {
    let directory = rules_of(&format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do \
         HostPortrayalEmit(id, '{instructions}', '') end"
    ));
    for (folder, file, text) in [
        ("AreaFills", "DOTS.xml", fill),
        ("Symbols", "BLOCK.svg", BLOCK),
    ] {
        std::fs::create_dir_all(directory.join(folder)).unwrap();
        std::fs::write(directory.join(folder).join(file), text).unwrap();
    }
    let mut request = request();
    request.catalogue.clone_from(&directory);
    ask(&mut request);
    let area: Made = made(
        Class::Light,
        "LightAllAround",
        square(span.0, span.1),
        Values::default(),
    );
    let picture = drawn(&[area], &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

fn places(picture: &super::Painted) -> Vec<(f64, f64)> {
    picture
        .picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Pattern { places, .. } => Some(places.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn black(picture: &super::Painted) -> Vec<(u32, u32)> {
    let black = colours(Palette::Day).0["CHBLK"];
    (0..picture.picture.width)
        .flat_map(|x| (0..picture.picture.height).map(move |y| (x, y)))
        .filter(|&(x, y)| pixel(picture, x, y) == black)
        .collect()
}

/// SPEC-0284, criteria 1 and 2. Five millimetres are 18.9 pixels.
#[test]
fn a_pattern_repeats_inside_its_area_alone() {
    let picture = picture("AreaFillReference:DOTS", LATTICE, &[]);
    let found = places(&picture);
    assert!(found.len() >= 25, "{found:?}");
    let step = 5.0 * 96.0 / 25.4;
    for (x, y) in &found {
        // Every place is on the lattice that starts at 0° on the equator, which is 0 pixels
        // east of the picture's west edge.
        assert!(((x / step) - (x / step).round()).abs() < 1e-6, "{x}");
        assert!(
            (90.0..210.0).contains(x) && (-10.0..=110.0).contains(y),
            "{x} {y}"
        );
    }
    let dark = black(&picture);
    assert!(dark.len() > 100, "{}", dark.len());
    assert!(
        dark.iter()
            .all(|&(x, y)| (100..200).contains(&x) && y < 100)
    );
    assert!(!picture.picture.left_out.contains_key("AreaFillReference"));
    assert_eq!(picture.features_drawn, 1);
}

/// SPEC-0284, criterion 3.
#[test]
fn a_pattern_lies_over_the_fill_and_goes_with_its_layer() {
    let both = "ViewingGroup:27070;AreaFillReference:DOTS;ColorFill:CHWHT";
    let shown = picture(both, LATTICE, &[]);
    assert!(matches!(
        shown.picture.shapes.last(),
        Some(PictureShape::Pattern { .. })
    ));
    let hidden = picture(both, LATTICE, &[ChartLayer::Lights]);
    assert!(places(&hidden).is_empty());
}

/// SPEC-0284, criteria 4, 5 and 7.
#[test]
fn a_pattern_that_cannot_be_drawn_is_counted() {
    for (instructions, fill) in [
        ("AreaFillReference:NOSUCH", LATTICE),
        ("AreaFillReference:../AreaFills/DOTS", LATTICE),
        ("AreaFillReference:DOTS", "<symbolFill/>"),
        (
            "AreaFillReference:DOTS",
            "<symbolFill><symbol reference=\"BLOCK\"/></symbolFill>",
        ),
        (
            "AreaFillReference:DOTS",
            &LATTICE.replace("<y>5</y>", "<y>0</y>"),
        ),
        (
            "AreaFillReference:DOTS",
            &LATTICE.replace("<x>5</x>", "<x>NaN</x>"),
        ),
        (
            "AreaFillReference:DOTS",
            &LATTICE.replace("<x>5</x>", "<x>0.001</x>"),
        ),
        (
            "AreaFillReference:DOTS",
            &LATTICE.replace("BLOCK", "NOSUCH"),
        ),
    ] {
        let picture = picture(instructions, fill, &[]);
        assert!(places(&picture).is_empty(), "{instructions} {fill}");
        assert_eq!(
            picture.picture.left_out["AreaFillReference"], 1,
            "{instructions} {fill}"
        );
    }
}

/// SPEC-0284, criterion 2: the lattice starts at 0° on the equator wherever the picture is.
#[test]
fn a_lattice_is_anchored_to_the_world() {
    let picture = of("AreaFillReference:DOTS", LATTICE, (1.0, 2.0), |request| {
        request.area = Some(Area {
            south: 0.25,
            north: 1.25,
            west: 0.37,
            east: 4.37,
        });
    });
    let found = places(&picture);
    assert!(found.len() >= 20, "{found:?}");
    let step = 5.0 * 96.0 / 25.4;
    // 0° is 37 pixels west of the picture, and the equator is at 125.0 pixels down, the north
    // edge being 1.25 degrees of Mercator northing.
    let down = 1.25_f64.to_radians().tan().asinh().to_degrees() * 100.0;
    for (x, y) in found {
        let (x, y) = ((x + 37.0) / step, (y - down) / step);
        assert!(
            (x - x.round()).abs() < 1e-6 && (y - y.round()).abs() < 1e-6,
            "{x} {y}"
        );
    }
}

/// SPEC-0284, criterion 1: no repeats are made for what the picture does not show.
#[test]
fn an_area_partly_or_wholly_off_the_picture_has_repeats_for_what_shows() {
    let partly = of("AreaFillReference:DOTS", LATTICE, (3.5, 9.0), |_| {});
    let found = places(&partly);
    assert!(found.len() >= 10, "{found:?}");
    assert!(
        found.iter().all(|&(x, _)| (340.0..=404.0).contains(&x)),
        "{found:?}"
    );
    for span in [(5.0, 9.0), (-9.0, -5.0)] {
        let off = of("AreaFillReference:DOTS", LATTICE, span, |_| {});
        assert!(places(&off).is_empty(), "{span:?}");
        assert_eq!(off.features_drawn, 0, "{span:?}");
    }
}
