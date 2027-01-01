//! SPEC-0274, criteria 1, 5 and 6: line styles in a picture.

use super::{catalogue, drawn, made, point, request, rows, rules_of};
use crate::model::{Class, Values};
use crate::pieces::Shape;
use crate::portray::{catalogue::read_text, linestyles};

/// A picture of land with rules that draw its outline in a style, with the catalogue's symbols.
fn picture(style: &str) -> engine_api::ChartPicture {
    let body = format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do \
         HostPortrayalEmit(id, 'LineInstruction:{style}', '') end"
    );
    let directory = rules_of(&body);
    for kind in ["Symbols", "LineStyles"] {
        std::fs::create_dir_all(directory.join(kind)).unwrap();
        for file in std::fs::read_dir(catalogue().join(kind)).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), directory.join(kind).join(file.file_name())).unwrap();
        }
    }
    let mut request = request();
    request.catalogue.clone_from(&directory);
    let along = Shape::Line(vec![point(0.1, 0.5), point(0.9, 0.5)]);
    let features = [made(Class::Land, "LandArea", along, Values::default())];
    let picture = drawn(&features, &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

/// SPEC-0274, criterion 1: every line style of the catalogue that is not composite.
#[test]
fn every_line_style_of_the_catalogue_is_read() {
    let mut read = 0;
    let mut composite = 0;
    for file in std::fs::read_dir(catalogue().join("LineStyles")).unwrap() {
        let path = file.unwrap().path();
        let text = read_text(&path).unwrap();
        if text.contains("compositeLineStyle") {
            composite += 1;
        } else {
            let style = linestyles::read(&text);
            assert!(style.is_ok(), "{}: {style:?}", path.display());
            read += 1;
        }
    }
    assert_eq!((read, composite), (57, 2));
}

/// SPEC-0274, criteria 3 to 5.
#[test]
fn an_outline_is_drawn_in_the_style_that_is_named() {
    let styled = picture("NAVARE51");
    assert!(!styled.left_out.contains_key("LineInstruction"));
    assert_eq!(styled.features_drawn, 1);
    // More than the same picture without the line, and in most of its length.
    let (with, without) = (rows(&styled), rows(&picture("NOSUCH01")));
    let changed = with.iter().zip(&without).filter(|(a, b)| a != b).count();
    assert!(changed > 200, "{changed}");
}

/// SPEC-0274, criterion 6.
#[test]
fn a_style_that_cannot_be_drawn_is_counted() {
    for style in ["NOSUCH01", "../LineStyles/NAVARE51", "INDHLT02"] {
        let picture = picture(style);
        assert_eq!(picture.left_out["LineInstruction"], 1, "{style}");
        assert_eq!(picture.features_drawn, 0);
    }
}
