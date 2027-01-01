//! SPEC-0275, criteria 1 to 3. The picture of these tests is about 1:4,200,000.

use super::{drawn, land, request, rules_of};
use crate::model::{Class, Value, Values};

/// A picture of one square of land, taken as the class, with a scale minimum.
fn picture(class: Class, minimum: &str) -> engine_api::ChartPicture {
    let body = format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do \
         HostPortrayalEmit(id, '{minimum}ColorFill:LANDA', '') end"
    );
    let directory = rules_of(&body);
    let mut request = request();
    request.catalogue.clone_from(&directory);
    let mut square = land(0.0);
    square.class = class;
    let picture = drawn(&[square], &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

/// SPEC-0275, criteria 1 and 2.
#[test]
fn a_feature_is_left_out_below_its_scale_minimum() {
    let hidden = picture(Class::Land, "ScaleMinimum:4000000;");
    assert_eq!(hidden.features_drawn, 0);
    assert_eq!(hidden.left_out["ScaleMinimum"], 1);
    for minimum in ["ScaleMinimum:4500000;", ""] {
        let shown = picture(Class::Land, minimum);
        assert_eq!(shown.features_drawn, 1, "{minimum}");
        assert!(!shown.left_out.contains_key("ScaleMinimum"));
    }
}

/// SPEC-0275, criterion 3.
#[test]
fn marks_and_dangers_are_drawn_at_every_scale() {
    for class in [
        Class::LateralBuoy,
        Class::Light,
        Class::Wreck,
        Class::UnderwaterRock,
    ] {
        assert_eq!(
            picture(class, "ScaleMinimum:1000;").features_drawn,
            1,
            "{class:?}"
        );
    }
}

/// SPEC-0275, criterion 1: the scale minimum of the chart reaches the IHO rules.
#[test]
fn the_rules_are_given_the_scale_minimum_of_a_feature() {
    let mut square = land(0.0);
    square.record.values = Values {
        scale_minimum: Value::Given(1_000_000),
        ..Values::default()
    };
    let picture = drawn(&[square], &request()).unwrap();
    assert_eq!(picture.left_out.get("ScaleMinimum"), Some(&1));
}
