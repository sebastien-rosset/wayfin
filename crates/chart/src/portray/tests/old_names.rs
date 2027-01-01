//! SPEC-0306: feature names from before S-101 2.0.

use super::{drawn, made, point, request, square};
use crate::model::{Attribute, Class, Code, Values};
use crate::pieces::Shape;

/// How many features the rules could not portray, and how many are drawn.
fn portrayed(name: &str, attributes: &[(&str, &str)]) -> (usize, usize) {
    portrayed_as(name, Shape::Point(point(2.0, 0.5)), attributes)
}

fn portrayed_as(name: &str, shape: Shape, attributes: &[(&str, &str)]) -> (usize, usize) {
    let mut feature = made(Class::Other, name, shape, Values::default());
    feature.record.attributes = attributes
        .iter()
        .map(|&(name, text)| Attribute {
            code: Code::Name(name.into()),
            text: text.to_owned(),
            national: false,
        })
        .collect();
    let picture = drawn(&[feature], &request()).unwrap();
    (picture.rules_failed, picture.features_drawn)
}

/// SPEC-0306, criterion 2.
#[test]
fn an_old_name_is_portrayed_as_the_current_one() {
    for name in [
        "BuoyLateral",
        "BuoyCardinal",
        "BuoyIsolatedDanger",
        "BuoySafeWater",
        "BuoySpecialPurposeGeneral",
        "BuoyInstallation",
        "BuoyNewDangerMarking",
        "BeaconLateral",
        "BeaconCardinal",
        "BeaconIsolatedDanger",
        "BeaconSafeWater",
        "BeaconSpecialPurposeGeneral",
    ] {
        assert_eq!(portrayed(name, &[]), (0, 1), "{name}");
    }
    for category in ["1", "2", "3", "4", "5", "7"] {
        let found = portrayed(
            "MooringWarpingFacility",
            &[("categoryOfMooringWarpingFacility", category)],
        );
        assert_eq!(found, (0, 1), "category {category}");
    }
    for name in [
        "RestrictedAreaNavigational",
        "RestrictedAreaRegulatory",
        "TrafficSeparationZone",
    ] {
        assert_eq!(portrayed_as(name, square(1.0, 2.0), &[]), (0, 1), "{name}");
    }
}
