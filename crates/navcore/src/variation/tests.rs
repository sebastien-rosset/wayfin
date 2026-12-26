//! SPEC-0148 criteria 8 and 9: the date the computed variation is for.

use std::time::Duration;

use engine_api::SourceId;
use geodesy::magnetic::Model;

use super::*;
use crate::store::{Config, PathConfig, Report};

fn key(path: &str) -> Key {
    Key::own(path).expect("a key")
}

fn model() -> Model {
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let g = if (n, m) == (1, 0) { -29_000.0 } else { 0.0 };
            text.push_str(&format!("{n} {m} {g} 0 0 0\n"));
        }
    }
    text.push_str("999999\n");
    Model::read(text.as_bytes()).expect("a model")
}

/// Whether the caution of an old model is raised with this date from a receiver and this date of
/// the engine.
fn out_of_date(sent: Option<i64>, engine: Option<f64>) -> bool {
    let mut config = Config::new();
    for path in ["navigation.position", "navigation.datetime"] {
        let settings = PathConfig::new(Duration::from_secs(2)).expect("a timeout");
        config = config.with_path(key(path), settings);
    }
    let mut store = Store::new(config);
    let source = SourceId::new("gps");
    let now = Monotonic::ZERO;
    let position = geodesy::Position::from_degrees(48.0, -5.0).expect("a place");
    let mut report = |path, value| store.apply(now, &key(path), &source, Report::good(value));
    report("navigation.position", Value::Position(position));
    if let Some(millis) = sent {
        report("navigation.datetime", Value::Time(millis));
    }
    store.tick(now);
    let mut alerts = Alerts::default();
    let mut variation = MagneticVariation::default();
    variation.set_models(Models::default().with(model()));
    let date = engine.and_then(Date::from_year);
    variation.update(&mut store, &mut alerts, now, date);
    alerts.tick(now);
    alerts
        .cell()
        .load()
        .iter()
        .any(|alert| alert.identity.kind == OUT_OF_DATE)
}

#[test]
fn the_engines_date_is_used_before_the_receivers() {
    // 1 July 2031, past the years of the model.
    let late = Some(1_940_630_400_000);
    assert!(!out_of_date(late, Some(2026.5)));
    assert!(out_of_date(None, Some(2031.5)));
    assert!(out_of_date(late, None));
    assert!(!out_of_date(None, Some(2026.5)));
}
