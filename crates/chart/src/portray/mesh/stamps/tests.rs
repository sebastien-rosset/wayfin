//! SPEC-0350, criteria 1 and 3.

#![allow(clippy::unwrap_used)]

use super::*;
use crate::model::Quality;
use crate::pieces::Piece;
use crate::portray::instructions::Plane;

fn point(longitude: f64, latitude: f64) -> Point {
    Point {
        longitude: (longitude * 1e7) as i32,
        latitude: (latitude * 1e7) as i32,
    }
}

fn symbol(along: bool) -> Symbol {
    Symbol {
        name: "BOYGEN01".to_owned(),
        at: None,
        offset: (25.4, 25.4),
        rotation: 10.0,
        along,
        scale: 2.0,
        place: 0.5,
    }
}

fn stamped(shape: Shape, symbol: &Symbol) -> Vec<Stamp> {
    let pieces = [Piece {
        shape,
        quality: Quality::default(),
    }];
    stamps(&pieces, symbol, 3).collect()
}

fn near(at: At, longitude: f64, latitude: f64) -> bool {
    let to = world(longitude, latitude);
    (at.0 - to.0).hypot(at.1 - to.1) < 1e-7
}

/// SPEC-0350, criterion 1.
#[test]
fn a_symbol_goes_to_the_points_the_line_or_the_area_of_its_feature() {
    let [stamp] = &stamped(Shape::Point(point(10.0, 50.0)), &symbol(false))[..] else {
        panic!();
    };
    assert!(near(stamp.at, 10.0, 50.0));
    // 25.4 mm are 96 pixels, right and up.
    assert_eq!(stamp.offset, [96.0, -96.0]);
    assert_eq!((stamp.turn, stamp.symbol), (10.0, 3));
    // Half way along a line eastwards, turned with it.
    let line = vec![point(10.0, 50.0), point(12.0, 50.0)];
    let [stamp] = &stamped(Shape::Line(line), &symbol(true))[..] else {
        panic!();
    };
    assert!(near(stamp.at, 11.0, 50.0));
    assert!((stamp.turn - 100.0).abs() < 1e-3);
    // Inside an area, and once.
    let ring = [(10.0, 50.0), (12.0, 50.0), (12.0, 52.0), (10.0, 52.0)];
    let ring = ring.map(|(x, y)| point(x, y)).to_vec();
    let [stamp] = &stamped(Shape::Area(vec![ring]), &symbol(false))[..] else {
        panic!();
    };
    assert!((stamp.at.0 - world(11.0, 0.0).0).abs() < 1e-7);
    // Where the rules say, whatever the feature is.
    let given = Symbol {
        at: Some((9.0, 40.0)),
        ..symbol(false)
    };
    let [stamp] = &stamped(Shape::Point(point(10.0, 50.0)), &given)[..] else {
        panic!();
    };
    assert!(near(stamp.at, 9.0, 40.0));
}

/// SPEC-0350, criteria 1 and 3.
#[test]
fn stamps_and_their_symbols_are_put_in_the_mesh_in_order() {
    let part = Part {
        runs: vec![vec![(0.0, 0.0), (25.4, 0.0), (0.0, 25.4), (0.0, 0.0)]],
        fill: Some(("F".to_owned(), 0.5)),
        stroke: Some(("S".to_owned(), 25.4)),
    };
    let at = |priority| (Plane::UnderRadar as u8, priority, SYMBOL);
    let stamp = |x| Stamp {
        at: (x, 0.5),
        offset: [1.0, 2.0],
        turn: 0.0,
        symbol: 0,
        from_pixels: 0.0,
    };
    let styles = Styles {
        symbols: vec![Drawing::Symbol(vec![part], 2.0)],
        stamps: vec![(at(9), stamp(0.25)), (at(3), stamp(0.75))],
        ..Styles::default()
    };
    let palette = [("F".to_owned(), [1, 0, 0]), ("S".to_owned(), [2, 0, 0])].into();
    let mesh = built(&Default::default(), &styles, &palette);
    let [fill, stroke] = &mesh.symbols[0].shapes[..] else {
        panic!();
    };
    assert_eq!(fill.width, 0.0);
    // 25.4 mm at twice the size.
    assert_eq!(fill.runs[0][1], [192.0, 0.0]);
    assert_eq!(stroke.width, 192.0);
    assert_eq!(mesh.colours, [[1, 0, 0, 128], [2, 0, 0, 255]]);
    // The lower priority first.
    let [under, over] = mesh.stamps[..] else {
        panic!();
    };
    assert!(under.rank < over.rank);
    // The nearer way round from the origin, here 0.
    assert_eq!((under.at[0], over.at[0]), (-0.25, 0.25));
}

/// SPEC-0351, criteria 1 and 3.
#[test]
fn a_text_that_differs_is_set_once_and_lies_over_the_symbols() {
    let label = |text: &str| Label {
        text: text.to_owned(),
        at: None,
        ray: None,
        offset: (0.0, 0.0),
        size: 9.0,
        colour: "F".to_owned(),
        across: engine_api::TextAcross::Start,
        down: engine_api::TextDown::Bottom,
        face: engine_api::TextFace::Regular,
        turn: 0.0,
    };
    let (mut known, mut symbols) = (Known::default(), Vec::new());
    let first = known.text(&label("Fl 6s"), &mut symbols);
    assert_eq!(known.text(&label("Fl 6s"), &mut symbols), first);
    assert_ne!(known.text(&label("Iso 4s"), &mut symbols), first);
    let styles = Styles {
        symbols,
        ..Styles::default()
    };
    let palette = [("F".to_owned(), [1, 0, 0])].into();
    let mesh = built(&Default::default(), &styles, &palette);
    let text = mesh.symbols[0].text.as_ref().unwrap();
    assert_eq!(
        (text.text.as_str(), text.size, text.colour),
        ("Fl 6s", 12.0, 0)
    );
    const { assert!(TEXT > SYMBOL) };
}
