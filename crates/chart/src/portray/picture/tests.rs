//! SPEC-0273, criteria 4 and 5: where symbols go on a feature, and their size.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use engine_api::PictureShape;

use super::{Frame, anchors, lines, reach, stamp, tile};
use crate::model::{Class, Code, FeatureId, Quality, Values};
use crate::pieces::{EdgeRef, Piece, Point, Shape, Topology};
use crate::portray::Colours;
use crate::portray::canvas::Canvas;
use crate::portray::instructions::Symbol;
use crate::portray::symbols;
use crate::query::Stored;
use crate::record::Record;

/// A frame with ten pixels a degree from (0, 0) at the top left, nearly, near the equator.
fn frame() -> Frame {
    Frame {
        west: 0.0,
        top: 0.0,
        scale: 10.0,
        width: 100,
        height: 100,
    }
}

fn point(x: i32, y: i32) -> Point {
    Point {
        longitude: x * 10_000_000,
        latitude: -y * 10_000_000,
    }
}

fn record() -> Record {
    Record {
        id: FeatureId {
            agency: 1,
            number: 1,
            subdivision: 1,
        },
        source: Code::Number(0),
        name: "".into(),
        values: Values::default(),
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
    }
}

fn pieces(shapes: Vec<Shape>) -> Vec<Piece> {
    shapes
        .into_iter()
        .map(|shape| Piece {
            shape,
            quality: Quality::default(),
        })
        .collect()
}

fn symbol() -> Symbol {
    Symbol {
        name: "X".into(),
        at: None,
        offset: (0.0, 0.0),
        rotation: 0.0,
        along: false,
        scale: 1.0,
        place: 0.5,
    }
}

fn places(shapes: Vec<Shape>, symbol: &Symbol) -> Vec<(i64, i64)> {
    let (record, pieces) = (record(), pieces(shapes));
    let stored = Stored {
        cell: "T",
        place: 0,
        class: Class::Other,
        record: &record,
        pieces: &pieces,
    };
    anchors(&frame(), &stored, symbol)
        .into_iter()
        .map(|one| (one.at.0.round() as i64, one.at.1.round() as i64))
        .collect()
}

fn box_of(west: i32, north: i32, wide: i32, high: i32) -> Shape {
    Shape::Area(vec![vec![
        point(west, north),
        point(west + wide, north),
        point(west + wide, north + high),
        point(west, north + high),
    ]])
}

/// SPEC-0274, criterion 5.
#[test]
fn a_style_runs_along_edges_that_go_on_from_each_other() {
    let used = |edge, reversed, masked| EdgeRef {
        edge,
        reversed,
        data_limit: false,
        masked,
    };
    let mut topology = Topology::default();
    topology.edges.insert(1, vec![point(0, 0), point(1, 0)]);
    // Runs towards the end of the first.
    topology.edges.insert(2, vec![point(2, 0), point(1, 0)]);
    topology.edges.insert(3, vec![point(2, 0), point(3, 0)]);
    topology.edges.insert(4, vec![point(5, 0), point(6, 0)]);
    let run = vec![
        used(1, false, false),
        used(2, true, false),
        used(3, false, false),
        used(4, false, false),
    ];
    topology.features.insert(0, vec![run]);
    let (record, pieces) = (
        record(),
        pieces(vec![Shape::Line(vec![point(8, 8), point(9, 9)])]),
    );
    let mut stored = Stored {
        cell: "T",
        place: 0,
        class: Class::Other,
        record: &record,
        pieces: &pieces,
    };
    let joined = vec![
        vec![point(0, 0), point(1, 0), point(2, 0), point(3, 0)],
        vec![point(5, 0), point(6, 0)],
    ];
    assert_eq!(lines(&stored, &topology, &[]), joined);
    // Only the edges that the rules name.
    assert_eq!(
        lines(&stored, &topology, &[1, 3]),
        [
            vec![point(0, 0), point(1, 0)],
            vec![point(2, 0), point(3, 0)]
        ]
    );
    // A masked edge parts the line.
    let parted = vec![
        used(1, false, false),
        used(2, true, true),
        used(3, false, false),
    ];
    topology.features.insert(0, vec![parted]);
    assert_eq!(
        lines(&stored, &topology, &[]),
        [
            vec![point(0, 0), point(1, 0)],
            vec![point(2, 0), point(3, 0)]
        ]
    );
    // Without edges in the store, the lines of the pieces.
    stored.place = 7;
    assert_eq!(
        lines(&stored, &topology, &[]),
        [vec![point(8, 8), point(9, 9)]]
    );
    assert!(lines(&stored, &topology, &[1]).is_empty());
}

/// SPEC-0273, criteria 3 and 5.
#[test]
fn a_symbol_goes_to_the_points_the_line_or_the_largest_piece_of_the_area() {
    let points = vec![Shape::Point(point(1, 2)), Shape::Point(point(3, 4))];
    assert_eq!(places(points, &symbol()), [(10, 20), (30, 40)]);
    let soundings = vec![Shape::Soundings(vec![(point(5, 6), 1.0)])];
    assert_eq!(places(soundings, &symbol()), [(50, 60)]);
    let line = vec![
        Shape::Line(vec![point(0, 0), point(2, 0)]),
        Shape::Line(vec![point(2, 0), point(8, 0)]),
    ];
    assert_eq!(places(line, &symbol()), [(40, 0)]);
    // The second piece is the largest, though neither the widest nor the first or last.
    let area = vec![box_of(0, 0, 6, 1), box_of(2, 2, 4, 4), box_of(8, 0, 1, 5)];
    assert_eq!(places(area, &symbol()), [(40, 40)]);
    let given = Symbol {
        at: Some((7.0, -3.0)),
        ..symbol()
    };
    assert_eq!(places(vec![box_of(0, 0, 2, 2)], &given), [(70, 30)]);
}

/// SPEC-0273, criterion 4: millimetres become pixels, scaled, for places and widths.
#[test]
fn a_symbol_has_its_size_in_millimetres() {
    let parts =
        symbols::read("<svg><path d=\"M -2,0 L 2,0\" class=\"sCHBLK\" stroke-width=\"1\"/></svg>")
            .unwrap();
    let colours = Colours([("CHBLK".to_owned(), [0, 0, 0])].into_iter().collect());
    let (record, pieces) = (record(), pieces(vec![Shape::Point(point(5, 5))]));
    let stored = Stored {
        cell: "T",
        place: 0,
        class: Class::Other,
        record: &record,
        pieces: &pieces,
    };
    let mut canvas = Canvas::new(100, 100, [255, 255, 255]);
    let twice = Symbol {
        scale: 2.0,
        ..symbol()
    };
    assert!(stamp(
        &mut canvas,
        &frame(),
        &stored,
        &twice,
        &parts,
        &colours
    ));
    let dark = |x: usize, y: usize| canvas.pixel(x, y)[0] < 128;
    let pixels = 96.0 / 25.4;
    // Four millimetres long and one wide, twice over, with round ends.
    let across = (0..100).filter(|&x| dark(x, 50)).count() as f64;
    assert!((across - 10.0 * pixels).abs() <= 2.0, "{across}");
    let high = (0..100).filter(|&y| dark(50, y)).count() as f64;
    assert!((high - 2.0 * pixels).abs() <= 1.0, "{high}");
}

/// SPEC-0275: the scale is that of the middle latitude, at 96 pixels an inch.
#[test]
fn the_scale_of_a_picture_is_that_of_its_middle() {
    // Ten pixels a degree: 11,131.949 m a pixel at the equator, and a pixel of 0.264583 mm.
    let equator = Frame {
        top: 5.0,
        ..frame()
    };
    assert!((equator.denominator() - 42_073_508.0).abs() < 100.0);
    // The Mercator northing of 60 degrees north, where a degree of longitude is half as long.
    let north = Frame {
        top: 60_f64.to_radians().tan().asinh().to_degrees() + 5.0,
        ..frame()
    };
    assert!((north.denominator() - 21_036_754.0).abs() < 100.0);
}

/// SPEC-0277: a pixel and its position are the same place, also off the equator and across the
/// 180° meridian.
#[test]
fn a_pixel_has_its_position() {
    for (west, top) in [(0.0, 5.0), (179.0, 60.0), (-123.0, 40.0)] {
        let frame = Frame {
            west,
            top,
            ..frame()
        };
        for at in [(0.0, 0.0), (40.0, 40.0), (95.0, 12.0)] {
            let position = frame.position(at).unwrap();
            let back = frame.pixel(Point::new(position));
            assert!(
                (back.0 - at.0).abs() < 1e-3 && (back.1 - at.1).abs() < 1e-3,
                "{west} {top} {at:?} {back:?}"
            );
        }
    }
}

/// SPEC-0279, criterion 1: a length on the ground takes more pixels away from the equator.
#[test]
fn a_metre_is_longer_on_the_picture_further_north() {
    // Ten pixels a degree of longitude; a degree of it is half as long at 60°.
    let at = |latitude| frame().pixels_a_metre(latitude);
    assert!((at(0.0) * 111_319.49 - 10.0).abs() < 1e-9);
    assert!((at(60.0) * 111_319.49 - 20.0).abs() < 1e-9);
}

/// SPEC-0284, criterion 1: the repeats that can touch an area are those within reach of it.
#[test]
fn a_tile_reaches_as_far_as_its_farthest_shape() {
    let fill = PictureShape::Fill {
        rings: vec![vec![(-3.0, 1.0), (2.0, 2.0)]],
        colour: [0; 3],
        cover: 1.0,
        soft: true,
    };
    let stroke = PictureShape::Stroke {
        segments: vec![[(1.0, -5.0), (2.0, 2.0)]],
        width: 4.0,
        colour: [0; 3],
    };
    assert!((reach(std::slice::from_ref(&fill)) - 3.0).abs() < 1e-9);
    assert!((reach(std::slice::from_ref(&stroke)) - 7.0).abs() < 1e-9);
    assert!((reach(&[fill, stroke]) - 7.0).abs() < 1e-9);
    assert!(reach(&[]).abs() < 1e-9);
}

/// SPEC-0284, criterion 1: the shapes of a tile are about its place.
#[test]
fn a_tile_is_about_its_pivot() {
    let svg = r#"<svg><path d="M -1,-2 L 1,2" class="sCHBLK" stroke-width="1"/>
        <rect class="fCHBLK" x="-1" y="-1" width="2" height="2"/></svg>"#;
    let colours = Colours([("CHBLK".to_owned(), [0; 3])].into());
    let shapes = tile(&symbols::read(svg).unwrap(), &colours);
    let millimetre = 96.0 / 25.4;
    let near = |found: (f64, f64), x: f64, y: f64| {
        (found.0 - x * millimetre).abs() < 1e-6 && (found.1 - y * millimetre).abs() < 1e-6
    };
    let [
        PictureShape::Stroke { segments, .. },
        PictureShape::Fill { rings, .. },
    ] = shapes.as_slice()
    else {
        panic!("{shapes:?}");
    };
    assert!(near(segments[0][0], -1.0, -2.0) && near(segments[0][1], 1.0, 2.0));
    assert!(near(rings[0][0], -1.0, -1.0) && near(rings[0][2], 1.0, 1.0));
}
