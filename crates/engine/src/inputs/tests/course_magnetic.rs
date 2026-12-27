//! SPEC-0170, criteria 1 and 2, in the running pipeline.

use engine_api::CoursePoint;
use geodesy::magnetic::{Date, Model, Models};
use geodesy::{Distance, Position};

use super::*;

/// A model of a tilted axial dipole.
fn model() -> Model {
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let (g, h) = match (n, m) {
                (1, 0) => (-29_000.0, 0.0),
                (1, 1) => (0.0, 4_500.0),
                _ => (0.0, 0.0),
            };
            text.push_str(&format!("{n} {m} {g} {h} 0 0\n"));
        }
    }
    text.push_str("999999\n");
    Model::read(text.as_bytes()).expect("a model")
}

/// Fixes for some seconds, a go to, and the course that results.
fn course(pipeline: &mut Pipeline, variation: &str) -> engine_api::LegValues {
    let fix = sentence(&format!(
        "GPRMC,120000,A,4807.038,N,01131.000,E,005.0,090.0,010726,{variation}"
    ));
    for second in 1..4 {
        line(pipeline, 0, second * 1000, fix.clone());
        pipeline.tick(ms(second * 1000));
        pipeline.tick(ms(second * 1000 + 100));
    }
    let to = CoursePoint {
        position: Position::from_degrees(48.2, 11.6).expect("a place"),
        name: "MARK".to_owned(),
    };
    pipeline
        .navigate(ms(3_100), |navigator, from, alerts, now| {
            navigator.go_to(to, from, alerts, now)
        })
        .expect("going");
    let (_, course) = pipeline.course();
    course.and_then(|course| course.values).expect("values")
}

#[test]
fn the_course_has_magnetic_values_from_the_variation_at_the_boat() {
    let mut pipeline = pipeline(&["gps"]);
    pipeline.set_variation(Models::default().with(model()), true);
    let values = course(&mut pipeline, ",");
    let place = Position::from_degrees(48.0 + 7.038 / 60.0, 11.0 + 31.0 / 60.0).expect("a place");
    let date = Date::from_year(2026.5).expect("a date");
    let want = model()
        .variation(place, Distance::ZERO, date)
        .expect("a variation")
        .variation;
    let magnetic = values.magnetic.expect("magnetic");
    assert!((magnetic.variation.radians() - want.radians()).abs() < 1e-9);
    let off = values.bearing.degrees() - want.degrees() - magnetic.bearing.degrees();
    assert!(off.rem_euclid(360.0).min(360.0 - off.rem_euclid(360.0)) < 1e-6);
}

#[test]
fn the_instrument_variation_is_used_when_there_is_no_model() {
    let mut pipeline = pipeline(&["gps"]);
    let values = course(&mut pipeline, "003.0,W");
    let magnetic = values.magnetic.expect("magnetic");
    assert!((magnetic.variation.degrees() + 3.0).abs() < 1e-9);
}

#[test]
fn with_neither_the_course_has_true_values_only() {
    let mut pipeline = pipeline(&["gps"]);
    assert_eq!(course(&mut pipeline, ",").magnetic, None);
}
