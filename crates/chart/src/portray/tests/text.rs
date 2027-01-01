//! SPEC-0289. The picture of these tests is 100 pixels a degree, about 1:4,200,000.

use engine_api::{
    ChartLayer, ChartPictureRequest, Palette, PictureShape, TextAcross, TextDown, TextFace,
};

use super::{colours, drawn, made, point, request, rules_of, square};
use crate::model::{Class, Values};
use crate::pieces::Shape;
use crate::portray::instructions::{self, Draw};

/// A picture of one feature that has the instructions: a point is at pixel (200, 50).
fn of(
    shape: Shape,
    instructions: &str,
    ask: impl FnOnce(&mut ChartPictureRequest),
) -> super::Painted {
    let directory = rules_of(&format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do \
         HostPortrayalEmit(id, '{instructions}', '') end"
    ));
    let mut request = request();
    request.catalogue.clone_from(&directory);
    ask(&mut request);
    let feature = made(Class::Light, "LightAllAround", shape, Values::default());
    let picture = drawn(&[feature], &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

fn at_point(instructions: &str) -> super::Painted {
    of(Shape::Point(point(2.0, 0.5)), instructions, |_| {})
}

/// The texts of a picture, each with its place.
fn texts(picture: &super::Painted) -> Vec<(String, (f64, f64))> {
    picture
        .picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { text, at, .. } => Some((text.clone(), *at)),
            _ => None,
        })
        .collect()
}

#[track_caller]
fn assert_place(found: (f64, f64), expected: (f64, f64)) {
    assert!(
        (found.0 - expected.0).abs() < 0.1 && (found.1 - expected.1).abs() < 0.1,
        "{found:?} is not {expected:?}"
    );
}

/// SPEC-0289, criteria 1 and 4.
#[test]
fn a_text_is_at_the_point_of_its_feature() {
    let picture = at_point("TextInstruction:Fl&mR&c 4s &a&sx");
    let found = picture
        .picture
        .shapes
        .iter()
        .find(|shape| matches!(shape, PictureShape::Text { .. }));
    let Some(PictureShape::Text {
        at,
        text,
        size,
        colour,
        across,
        down,
        face,
        turn,
    }) = found
    else {
        panic!("no text: {:?}", picture.picture.shapes);
    };
    assert_eq!(text, "Fl,R: 4s &;x");
    assert_place(*at, (200.0, 50.0));
    assert!((size - 10.0 * 96.0 / 72.0).abs() < 1e-9);
    assert_eq!(*colour, colours(Palette::Day).0["CHBLK"]);
    assert_eq!((*across, *down), (TextAcross::Start, TextDown::Bottom));
    assert_eq!(*face, TextFace::Regular);
    assert!(turn.abs() < 1e-9);
    assert!(!picture.picture.left_out.contains_key("TextInstruction"));
    assert_eq!(picture.features_drawn, 1);
}

/// SPEC-0289, criterion 1: a line has its text in the middle, an area inside.
#[test]
fn a_line_and_an_area_have_their_text_within() {
    let line = Shape::Line(vec![point(1.0, 0.5), point(3.0, 0.5)]);
    let line = of(line, "TextInstruction:x", |_| {});
    assert_place(texts(&line)[0].1, (200.0, 50.0));
    let area = of(square(1.0, 2.0), "TextInstruction:x", |_| {});
    let (_, at) = texts(&area)[0].clone();
    assert!(at.0 > 100.0 && at.0 < 200.0, "{at:?}");
    assert!(at.1 > 0.0 && at.1 < 100.0, "{at:?}");
}

/// SPEC-0289, criteria 2 and 4. Ten millimetres are 37.8 pixels.
#[test]
fn a_text_moves_and_takes_the_size_and_alignment_it_is_given() {
    let picture = at_point(
        "LocalOffset:10,10;TextVerticalOffset:-5;FontSize:12;FontColor:CHWHT;\
         TextAlignHorizontal:End;TextAlignVertical:Top;TextInstruction:a;\
         TextAlignHorizontal:Center;TextAlignVertical:Center;TextInstruction:b",
    );
    let found: Vec<_> = picture
        .picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text {
                at,
                size,
                colour,
                across,
                down,
                ..
            } => Some((*at, *size, *colour, *across, *down)),
            _ => None,
        })
        .collect();
    let white = colours(Palette::Day).0["CHWHT"];
    let place = (200.0 + 37.8, 50.0 - 18.9);
    assert_eq!(found.len(), 2);
    for (at, size, colour, ..) in &found {
        assert_place(*at, place);
        assert!((size - 16.0).abs() < 1e-9);
        assert_eq!(*colour, white);
    }
    assert_eq!((found[0].3, found[0].4), (TextAcross::End, TextDown::Top));
    assert_eq!(
        (found[1].3, found[1].4),
        (TextAcross::Centre, TextDown::Centre)
    );
}

/// SPEC-0289, criterion 3.
#[test]
fn a_text_goes_to_the_end_of_a_ray() {
    let picture = at_point(
        "AugmentedRay:GeographicCRS,90,LocalCRS,10;LinePlacement:Relative,1;TextInstruction:a;\
         ClearGeometry;TextInstruction:b",
    );
    let found = texts(&picture);
    assert_place(found[0].1, (237.8, 50.0));
    assert_place(found[1].1, (200.0, 50.0));
}

/// SPEC-0289, criterion 5.
#[test]
fn an_empty_text_and_an_unknown_colour_are_counted() {
    let picture = at_point("TextInstruction:;FontColor:NOSUCH;TextInstruction:a");
    assert!(texts(&picture).is_empty());
    assert_eq!(picture.picture.left_out["TextInstruction"], 2);
    let long = "é".repeat(300);
    let picture = at_point(&format!("TextInstruction:{long}"));
    assert_eq!(texts(&picture)[0].0, "é".repeat(256));
}

/// SPEC-0289, criterion 6.
#[test]
fn text_lies_over_the_lines_of_its_priority_and_goes_with_its_layer() {
    let both = "ViewingGroup:23,27070;TextInstruction:a;TextInstruction:b;\
                LineStyle:_simple_,,1,CHBLK;AugmentedRay:GeographicCRS,90,LocalCRS,10;\
                LineInstruction:_simple_";
    let picture = at_point(both);
    assert_eq!(texts(&picture).len(), 2);
    assert!(matches!(
        picture.picture.shapes.last(),
        Some(PictureShape::Text { text, .. }) if text == "b"
    ));
    let hidden = of(Shape::Point(point(2.0, 0.5)), both, |request| {
        request.hidden = vec![ChartLayer::Lights];
    });
    assert!(texts(&hidden).is_empty());
}

/// SPEC-0289, criterion 9.
#[test]
fn no_instruction_of_a_text_panics() {
    for instructions in [
        "FontSize:NaN;TextInstruction:a",
        "FontSize:-3;LocalOffset:inf,1e300;TextInstruction:a",
        "TextVerticalOffset:x;FontColor:;TextInstruction:&",
    ] {
        let _ = at_point(instructions);
    }
}

/// SPEC-0289, criterion 4, and SPEC-0284, criterion 4.
#[test]
fn a_size_out_of_range_and_a_pattern_without_a_place_are_not_taken() {
    let size = |points: &str| {
        let read = instructions::read(&format!("FontSize:{points};TextInstruction:a"));
        let Draw::Text(_, label) = &read.draws[0] else {
            panic!("{read:?}");
        };
        label.size
    };
    for (given, taken) in [
        ("100", 100.0),
        ("0.5", 0.5),
        ("101", 10.0),
        ("0", 10.0),
        ("-3", 10.0),
    ] {
        assert!((size(given) - taken).abs() < 1e-9, "{given}");
    }
    for text in [
        "AreaFillReference:",
        "AugmentedRay:GeographicCRS,90,LocalCRS,10;AreaFillReference:DIAMOND1",
    ] {
        let read = instructions::read(text);
        assert!(read.draws.is_empty(), "{read:?}");
        assert_eq!(read.left_out["AreaFillReference"], 1);
    }
}

/// SPEC-0298, criterion 1.
#[test]
fn a_text_has_the_face_that_the_rules_set() {
    let picture = at_point(
        "TextInstruction:a;FontSlant:Italics;TextInstruction:b;FontWeight:Light;\
         TextInstruction:c;FontSlant:;TextInstruction:d;FontWeight:;TextInstruction:e",
    );
    let faces: Vec<_> = picture
        .picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { face, .. } => Some(*face),
            _ => None,
        })
        .collect();
    assert_eq!(
        faces,
        [
            TextFace::Regular,
            TextFace::Italic,
            TextFace::Italic,
            TextFace::Light,
            TextFace::Regular
        ]
    );
}

/// SPEC-0298, criterion 3.
#[test]
fn a_text_that_the_rules_rotate_says_how_far() {
    let turn_of = |instructions: &str| {
        let picture = at_point(instructions);
        picture.picture.shapes.iter().find_map(|shape| match shape {
            PictureShape::Text { turn, .. } => Some(*turn),
            _ => None,
        })
    };
    assert_eq!(
        turn_of("Rotation:GeographicCRS,45;TextInstruction:x"),
        Some(45.0)
    );
    assert_eq!(
        turn_of("Rotation:PortrayalCRS,0;TextInstruction:x"),
        Some(0.0)
    );
}

/// SPEC-0306, criterion 1: the middle of this area is west of the picture.
#[test]
fn an_area_that_reaches_out_of_the_picture_has_its_text_in_what_is_seen() {
    let found = texts(&of(square(-3.0, 0.5), "TextInstruction:x", |_| {}));
    assert_eq!(found.len(), 1);
    assert_place(found[0].1, (25.0, 50.0));
    // None of it is seen.
    let away = of(square(-3.0, -2.0), "TextInstruction:x", |_| {});
    assert_eq!(texts(&away), []);
}
