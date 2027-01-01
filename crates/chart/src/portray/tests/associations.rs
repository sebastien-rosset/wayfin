//! SPEC-0301: the links between features that the rules follow.

use engine_api::PictureShape;

use super::{Made, drawn, made, point, request};
use crate::model::{Attribute, Class, Code, FeatureId, Link, Relation, Values};
use crate::pieces::Shape;

fn identifier(number: u32) -> FeatureId {
    FeatureId {
        agency: 1,
        number,
        subdivision: 1,
    }
}

/// A point feature with attributes, numbered, linked to others.
fn at(
    name: &str,
    number: u32,
    longitude: f64,
    attributes: &[(&str, &str)],
    links: &[(u32, Relation)],
) -> Made {
    let mut feature = made(
        Class::Other,
        name,
        Shape::Point(point(longitude, 0.5)),
        Values::default(),
    );
    feature.record.id = identifier(number);
    feature.record.attributes = attributes
        .iter()
        .map(|&(name, text)| Attribute {
            code: Code::Name(name.into()),
            text: text.to_owned(),
            national: false,
        })
        .collect();
    feature.record.links = links
        .iter()
        .map(|&(target, relation)| Link {
            target: identifier(target),
            relation,
        })
        .collect();
    feature
}

/// Where the text that says `said` is, across.
fn across(features: &[Made], said: &str) -> Vec<f64> {
    let picture = drawn(features, &request()).unwrap();
    assert_eq!(picture.rules_failed, 0);
    picture
        .picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { text, at, .. } if text.contains(said) => Some(at.0.round()),
            _ => None,
        })
        .collect()
}

/// Whether the one name is beside the buoy, at pixel 50, and not at its place, at 250.
fn beside_the_buoy(features: &[Made]) -> bool {
    match across(features, "Bell")[..] {
        [at] => at < 150.0,
        ref found => panic!("not one name: {found:?}"),
    }
}

/// A buoy with a name, and a place for that name one square to the east.
fn placed(of_the_buoy: &[(u32, Relation)], of_the_place: &[(u32, Relation)]) -> Vec<Made> {
    vec![
        at("TextPlacement", 2, 2.5, &[("textType", "1")], of_the_place),
        at(
            "SpecialPurposeGeneralBuoy",
            1,
            0.5,
            &[("featureName.name", "Bell"), ("featureName.nameUsage", "1")],
            of_the_buoy,
        ),
    ]
}

/// SPEC-0301, criterion 1.
#[test]
fn a_name_goes_where_its_text_placement_says() {
    assert!(beside_the_buoy(&placed(&[], &[])));
    assert!(!beside_the_buoy(&placed(&[(2, Relation::Peer)], &[])));
    assert!(!beside_the_buoy(&placed(&[], &[(1, Relation::Peer)])));
}

/// SPEC-0301, criterion 1: a link to what is not there changes nothing.
#[test]
fn a_link_to_nothing_is_passed_over() {
    assert!(beside_the_buoy(&placed(&[(9, Relation::Peer)], &[])));
}

/// SPEC-0301, criterion 2.
#[test]
fn a_distance_mark_on_a_structure_has_no_symbol_of_its_own() {
    let symbols = |links: &[(u32, Relation)]| {
        let mark = at("DistanceMark", 1, 0.5, &[], links);
        let pile = at("Pile", 2, 2.5, &[], &[]);
        let mut alone = drawn(&[mark, pile], &request()).unwrap();
        assert_eq!(alone.rules_failed, 0);
        std::mem::take(&mut alone.picture.shapes)
            .iter()
            .filter(|shape| touches(shape, 0.0..100.0))
            .count()
    };
    assert!(symbols(&[]) > 0);
    assert_eq!(symbols(&[(2, Relation::Master)]), 0);
}

/// Whether a shape has a corner within a span of pixels across.
fn touches(shape: &PictureShape, span: std::ops::Range<f64>) -> bool {
    match shape {
        PictureShape::Fill { rings, .. } => rings.iter().flatten().any(|at| span.contains(&at.0)),
        PictureShape::Stroke { segments, .. } => {
            segments.iter().flatten().any(|at| span.contains(&at.0))
        }
        PictureShape::Text { at, .. } => span.contains(&at.0),
        PictureShape::Pattern { .. } => false,
    }
}
