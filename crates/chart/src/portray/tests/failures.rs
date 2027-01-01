//! SPEC-0295.

use super::{drawn, made, point, request, square};
use crate::model::{Attribute, Class, Code, Values};
use crate::pieces::Shape;

fn at(longitude: f64) -> Shape {
    Shape::Point(point(longitude, 0.5))
}

/// SPEC-0295, criterion 1.
#[test]
fn what_s101_does_not_chart_is_neither_drawn_nor_counted_as_failed() {
    let mut features = vec![
        made(Class::Other, "C_AGGR", at(0.5), Values::default()),
        made(Class::Other, "C_ASSO", at(1.0), Values::default()),
        made(Class::Other, "C_STAC", at(1.5), Values::default()),
        made(
            Class::Coverage,
            "M_COVR",
            square(2.0, 3.0),
            Values::default(),
        ),
        made(Class::Other, "CTRPNT", at(3.5), Values::default()),
    ];
    let mut nowhere = made(Class::Other, "Obstruction", at(0.5), Values::default());
    nowhere.pieces.clear();
    features.push(nowhere);
    let picture = drawn(&features, &request()).unwrap();
    assert_eq!((picture.features_drawn, picture.rules_failed), (0, 0));
}

/// SPEC-0295, criterion 2.
#[test]
fn a_hazard_with_no_depth_is_portrayed_and_not_given_the_default_symbol() {
    for name in ["Obstruction", "Wreck", "UnderwaterAwashRock"] {
        for water_level in ["1", "2", "7"] {
            let mut hazard = made(Class::Obstruction, name, at(0.5), Values::default());
            hazard.record.attributes = vec![Attribute {
                code: Code::Name("waterLevelEffect".into()),
                text: water_level.to_owned(),
                national: false,
            }];
            let picture = drawn(&[hazard], &request()).unwrap();
            assert_eq!(picture.rules_failed, 0, "{name} {water_level}");
            assert_eq!(picture.features_drawn, 1, "{name} {water_level}");
        }
    }
}
