//! SPEC-0301: the links between features that the rules follow.

use engine_api::PictureShape;

use super::{Made, drawn, made, point, request};
use crate::model::{Attribute, Class, Code, FeatureId, Link, Values};
use crate::pieces::Shape;

fn identifier(number: u32) -> FeatureId {
    FeatureId {
        agency: 1,
        number,
        subdivision: 1,
    }
}

/// A link as a test says it: to which feature, by which association, and the other's role.
type Tie = (u32, Option<&'static str>, Option<&'static str>);

const NAMED_AT: Tie = (2, Some("TextAssociation"), Some("theCartographicText"));
const NAMES: Tie = (1, Some("TextAssociation"), Some("thePositionProvider"));

/// A point feature with attributes, numbered, linked to others.
fn at(
    name: &str,
    number: u32,
    longitude: f64,
    attributes: &[(&str, &str)],
    links: &[Tie],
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
        .map(|&(target, association, role)| Link {
            target: identifier(target),
            association: association.map(Into::into),
            role: role.map(Into::into),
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
fn placed(of_the_buoy: &[Tie], of_the_place: &[Tie]) -> Vec<Made> {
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

/// SPEC-0301, criteria 1 and 3.
#[test]
fn a_name_goes_where_its_text_placement_says() {
    assert!(beside_the_buoy(&placed(&[], &[])));
    assert!(!beside_the_buoy(&placed(&[NAMED_AT], &[])));
    // Followed from the other end, where the roles are turned about.
    assert!(!beside_the_buoy(&placed(&[], &[NAMES])));
}

/// SPEC-0301, criterion 3: the association is the one said, not guessed from what is linked.
#[test]
fn a_link_of_another_association_places_no_name() {
    for other in [
        (2, None, None),
        (2, Some("AidsToNavigationAssociation"), Some("theComponent")),
    ] {
        assert!(beside_the_buoy(&placed(&[other], &[])), "{other:?}");
    }
}

/// SPEC-0301, criterion 1: a link to what is not there changes nothing.
#[test]
fn a_link_to_nothing_is_passed_over() {
    let nowhere = (9, Some("TextAssociation"), Some("theCartographicText"));
    assert!(beside_the_buoy(&placed(&[nowhere], &[])));
}

/// SPEC-0301, criteria 2 and 3.
#[test]
fn a_distance_mark_on_a_structure_has_no_symbol_of_its_own() {
    let symbols = |of_the_mark: &[Tie], of_the_pile: &[Tie]| {
        let mark = at("DistanceMark", 1, 0.5, &[], of_the_mark);
        let pile = at("Pile", 2, 2.5, &[], of_the_pile);
        let mut alone = drawn(&[mark, pile], &request()).unwrap();
        assert_eq!(alone.rules_failed, 0);
        std::mem::take(&mut alone.picture.shapes)
            .iter()
            .filter(|shape| touches(shape, 0.0..100.0))
            .count()
    };
    let stands_on = (2, Some("StructureEquipment"), Some("theStructure"));
    let carries = (1, Some("StructureEquipment"), Some("theEquipment"));
    assert!(symbols(&[], &[]) > 0);
    assert_eq!(symbols(&[stands_on], &[]), 0);
    assert_eq!(symbols(&[], &[carries]), 0);
    // A pile that stands on the mark, or is only grouped with it, leaves the symbol.
    let under = (2, Some("StructureEquipment"), Some("theEquipment"));
    let grouped = (2, Some("RangeSystemAggregation"), Some("theComponent"));
    assert!(symbols(&[under], &[]) > 0);
    assert!(symbols(&[grouped], &[]) > 0);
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
