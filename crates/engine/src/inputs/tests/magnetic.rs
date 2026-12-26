//! SPEC-0148 criteria 7 to 10: the computed variation in the running pipeline.

use geodesy::magnetic::{Date, Model, Models};
use geodesy::{Distance, Position};

use super::*;

const VARIATION: &str = "navigation.magneticVariation";
const MODEL: &str = "derived:magnetic-model";

/// A model of an axial dipole of this strength with a tilt.
fn model(g10: f64) -> Model {
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let (g, h) = match (n, m) {
                (1, 0) => (g10, 0.0),
                (1, 1) => (0.0, 4_500.0),
                _ => (0.0, 0.0),
            };
            text.push_str(&format!("{n} {m} {g} {h} 0 0\n"));
        }
    }
    text.push_str("999999\n");
    Model::read(text.as_bytes()).expect("a model")
}

fn expected(model: &Model) -> f64 {
    let place = Position::from_degrees(48.0 + 7.038 / 60.0, 11.0 + 31.0 / 60.0).expect("a place");
    model
        .variation(
            place,
            Distance::ZERO,
            Date::from_year(2026.5).expect("a date"),
        )
        .expect("a variation")
        .variation
        .radians()
}

/// A fix on 1 July 2026, with the variation field as given.
fn rmc(variation: &str) -> Vec<u8> {
    sentence(&format!(
        "GPRMC,120000,A,4807.038,N,01131.000,E,005.0,090.0,010726,{variation}"
    ))
}

fn boat(model_first: bool, g10: f64) -> Pipeline {
    let mut pipeline = pipeline(&["gps"]);
    pipeline.set_variation(Models::default().with(model(g10)), model_first);
    pipeline
}

/// The value selected for the variation, and its source.
fn variation(pipeline: &Pipeline, millis: u64) -> Option<(f64, String)> {
    let key = Key::own(VARIATION).expect("a key");
    let source = pipeline
        .cell()
        .load()
        .sources(&key, ms(millis))
        .into_iter()
        .find(|source| source.selected)?;
    let reading = source.reading.filter(|r| r.freshness == Freshness::Fresh)?;
    match reading.value {
        Value::Number(number) => Some((number, source.source.as_str().to_owned())),
        _ => None,
    }
}

/// One line and one tick a second.
fn run(pipeline: &mut Pipeline, seconds: std::ops::Range<u64>, lines: &[Vec<u8>]) {
    for second in seconds {
        for bytes in lines {
            line(pipeline, 0, second * 1000, bytes.clone());
        }
        // A computed value is selected at the tick after it is made.
        pipeline.tick(ms(second * 1000));
        pipeline.tick(ms(second * 1000 + 100));
    }
}

#[test]
fn a_fix_gives_the_variation_there_and_then_until_it_goes_stale() {
    let mut pipeline = boat(true, -29_000.0);
    assert_eq!(variation(&pipeline, 0), None);
    run(&mut pipeline, 1..3, &[rmc(",")]);
    let (value, source) = variation(&pipeline, 2_100).expect("a variation");
    assert_eq!(source, MODEL);
    // The date of the sentence: the model holds no change in a year here.
    assert!((value - expected(&model(-29_000.0))).abs() < 1e-12);
    pipeline.tick(ms(60_000));
    assert_eq!(variation(&pipeline, 60_000), None);
}

#[test]
fn the_setting_says_whether_the_model_or_the_instrument_is_used() {
    for (model_first, wanted) in [(true, MODEL), (false, "nmea0183:gps:GPRMC")] {
        let mut pipeline = boat(model_first, -29_000.0);
        run(&mut pipeline, 1..40, &[rmc("003.0,W")]);
        let (_, source) = variation(&pipeline, 39_100).expect("a variation");
        assert_eq!(source, wanted, "model first: {model_first}");
    }
}

#[test]
fn with_no_model_the_instrument_is_used() {
    let mut pipeline = pipeline(&["gps"]);
    run(&mut pipeline, 1..3, &[rmc("003.0,W")]);
    let (value, source) = variation(&pipeline, 2_100).expect("a variation");
    assert_eq!(source, "nmea0183:gps:GPRMC");
    assert!((value + 3.0_f64.to_radians()).abs() < 1e-12);
}

#[test]
fn a_magnetic_compass_has_a_true_heading_and_a_true_wind_from_the_model() {
    let mut pipeline = boat(true, -29_000.0);
    let lines = [
        rmc(","),
        sentence("HCHDM,090.0,M"),
        sentence("IIMWV,045.0,R,010.0,N,A"),
    ];
    run(&mut pipeline, 1..4, &lines);
    let heading = pipeline.fresh_heading(ms(3_100)).expect("a heading");
    let want = std::f64::consts::FRAC_PI_2 + expected(&model(-29_000.0));
    assert!((heading.radians() - want).abs() < 1e-12);
    let key = Key::own("environment.wind.directionTrue").expect("a key");
    let sources = pipeline.cell().load().sources(&key, ms(3_100));
    let reading = sources
        .into_iter()
        .find(|s| s.selected)
        .and_then(|s| s.reading)
        .expect("a wind over the ground");
    assert_eq!(reading.freshness, Freshness::Fresh);
    let knot = 1852.0 / 3600.0;
    let wind = navcore::wind::over_ground(
        45.0_f64.to_radians(),
        10.0 * knot,
        want,
        Some(std::f64::consts::FRAC_PI_2),
        5.0 * knot,
    )
    .expect("a wind");
    let Value::Number(direction) = reading.value else {
        panic!("not a number");
    };
    assert!((direction - wind.direction).abs() < 1e-9);
}

fn cautions(pipeline: &Pipeline) -> Vec<String> {
    pipeline
        .alerts()
        .load()
        .iter()
        .filter(|alert| alert.condition == Condition::Active)
        .map(|alert| alert.identity.kind.to_string())
        .filter(|kind| kind.starts_with("magnetic."))
        .collect()
}

#[test]
fn an_old_model_and_a_place_near_the_pole_each_raise_a_caution() {
    let mut pipeline = boat(true, -29_000.0);
    run(&mut pipeline, 1..3, &[rmc(",")]);
    assert_eq!(cautions(&pipeline), Vec::<String>::new());
    let late = sentence("GPRMC,120000,A,4807.038,N,01131.000,E,005.0,090.0,010731,,");
    run(&mut pipeline, 3..6, &[late]);
    assert_eq!(cautions(&pipeline), ["magnetic.model-out-of-date"]);
    // The value is still good.
    assert!(variation(&pipeline, 5_100).is_some());
    run(&mut pipeline, 6..9, &[rmc(",")]);
    assert_eq!(cautions(&pipeline), Vec::<String>::new());

    // A field weak enough for the caution zone at this place.
    let mut pipeline = boat(true, -5_000.0);
    run(&mut pipeline, 1..3, &[rmc(",")]);
    assert_eq!(cautions(&pipeline), ["magnetic.compass-unreliable"]);
}

#[test]
fn when_the_selected_source_stops_the_other_is_selected() {
    for (model_first, first, then) in [
        (true, MODEL, "nmea0183:gps:GPRMC"),
        (false, "nmea0183:gps:GPRMC", MODEL),
    ] {
        let mut pipeline = boat(model_first, -29_000.0);
        run(&mut pipeline, 1..40, &[rmc("003.0,W")]);
        assert_eq!(variation(&pipeline, 39_100).expect("a variation").1, first);
        if model_first {
            // The model stops: it is taken away, and the receiver goes on.
            pipeline.set_variation(Models::default(), model_first);
            run(&mut pipeline, 40..80, &[rmc("003.0,W")]);
        } else {
            // The instrument stops: the sentences no longer give a variation.
            run(&mut pipeline, 40..80, &[rmc(",")]);
        }
        assert_eq!(variation(&pipeline, 79_100).expect("a variation").1, then);
    }
}

#[test]
fn a_void_fix_gives_no_variation_and_clears_the_caution() {
    let mut pipeline = boat(true, -5_000.0);
    run(&mut pipeline, 1..3, &[rmc(",")]);
    assert_eq!(cautions(&pipeline), ["magnetic.compass-unreliable"]);
    assert!(variation(&pipeline, 2_100).is_some());
    let void = sentence("GPRMC,120000,V,,,,,,,010726,,");
    run(&mut pipeline, 3..5, &[void]);
    assert_eq!(variation(&pipeline, 4_100), None);
    assert_eq!(cautions(&pipeline), Vec::<String>::new());
}
