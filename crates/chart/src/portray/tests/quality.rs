//! SPEC-0296.

use super::{Painted, made, point, request};
use crate::model::{Class, Quality, Value, Values};
use crate::pieces::{EdgeRef, Shape, Topology};
use crate::portray::draw;
use crate::query::Stored;

/// A coastline of one edge, whose position has the given quality.
fn coast(quality: Option<u8>) -> Painted {
    let line = vec![point(0.0, 0.5), point(4.0, 0.5)];
    let feature = made(
        Class::Coastline,
        "Coastline",
        Shape::Line(line.clone()),
        Values::default(),
    );
    let mut topology = Topology::default();
    topology.edges.insert(0, line);
    let used = EdgeRef {
        edge: 0,
        reversed: false,
        data_limit: false,
        masked: false,
    };
    topology.features.insert(0, vec![vec![used]]);
    topology
        .positions
        .extend(quality.map(|quality| (0, quality)));
    let stored = [Stored {
        cell: "TEST",
        place: 0,
        class: feature.class,
        record: &feature.record,
        pieces: &feature.pieces,
    }];
    Painted::of(draw(&stored, &topology, &request()).unwrap())
}

/// A rock at a point whose position has the given quality.
fn rock(quality: Option<u8>) -> Painted {
    let mut feature = made(
        Class::Obstruction,
        "UnderwaterAwashRock",
        Shape::Point(point(2.0, 0.5)),
        Values::default(),
    );
    feature
        .record
        .qualities
        .extend(quality.map(|quality| Quality {
            position: Value::Given(quality),
            accuracy: Value::Absent,
        }));
    super::drawn(&[feature], &request()).unwrap()
}

/// SPEC-0296, criteria 2 and 4.
#[test]
fn an_approximate_coastline_is_drawn_as_a_low_accuracy_line() {
    let plain = coast(None);
    assert_eq!(coast(Some(1)).picture, plain.picture, "surveyed");
    let approximate = coast(Some(4));
    assert_ne!(approximate.png, plain.png);
    assert_eq!(approximate.rules_failed, 0);
    assert!(!approximate.left_out.contains_key("LineInstruction"));
    assert_eq!(approximate.features_drawn, 1);
}

/// SPEC-0296, criteria 3 and 4.
#[test]
fn an_approximate_danger_has_the_low_accuracy_symbol() {
    let plain = rock(None);
    assert_eq!(rock(Some(1)).picture, plain.picture, "surveyed");
    let approximate = rock(Some(4));
    assert_eq!(approximate.rules_failed, 0);
    assert!(approximate.shapes.len() > plain.shapes.len());
}
