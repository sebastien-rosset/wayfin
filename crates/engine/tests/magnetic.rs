//! SPEC-0148 criteria 11 and 14: a client asks for variation and leg courses with no engine
//! running and no input.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;

use engine_api::{Date, Distance, LegLine, Magnetic, MagneticError, NoVariation, Position};

fn folder(name: &str, model: bool) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("magnetic-api-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    if model {
        let mut text = String::from("2025.0 TEST 01/01/2025\n");
        for n in 1..=12 {
            for m in 0..=n {
                let g = if (n, m) == (1, 0) { -29_000 } else { 0 };
                let h = if (n, m) == (1, 1) { 4_500 } else { 0 };
                text.push_str(&format!("{n} {m} {g} {h} 0 0\n"));
            }
        }
        std::fs::write(folder.join("WMM.COF"), text + "999999\n").expect("written");
    }
    folder
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

#[test]
fn a_client_asks_at_any_place_and_date() {
    let magnetic = engine::magnetic(&folder("model", true));
    let date = Date::from_year(2027.0).expect("a date");
    let found = magnetic
        .variation(at(40.0, -30.0), date)
        .expect("a variation");
    assert!(found.uncertainty.degrees() > 0.0);
    let info = magnetic.model(date).expect("a model");
    assert_eq!((info.name.as_str(), info.valid_until), ("TEST", 2030.0));
    assert_eq!(
        magnetic.variation(at(40.0, -30.0), Date::from_year(2000.0).expect("a date")),
        Err(MagneticError::NoVariation(NoVariation::BeforeEpoch))
    );
    let leg = LegLine::rhumb_line(at(40.0, -30.0), at(40.0, -20.0));
    let course = magnetic
        .course_at(&leg, Distance::ZERO, date)
        .expect("a course");
    let turned = course.magnetic.expect("a magnetic course");
    assert_eq!(turned.variation, found);
}

#[test]
fn with_no_file_the_built_in_model_answers() {
    let magnetic = engine::magnetic(&folder("none", false));
    let date = Date::from_year(2026.0).expect("a date");
    let info = magnetic.model(date).expect("a model");
    assert_eq!((info.name.as_str(), info.valid_until), ("WMM-2025", 2030.0));
    assert_eq!(magnetic.problem(), None);
    assert!(magnetic.variation(at(0.0, 0.0), date).is_ok());
}

#[test]
fn a_started_engine_says_that_a_model_file_is_not_used() {
    let data = folder("said", false);
    std::fs::write(data.join("WMM.COF"), "nonsense").expect("written");
    let engine = engine::start(&data).expect("started");
    let notices = engine_api::Engine::notices(&engine, 0);
    assert!(
        notices
            .iter()
            .any(|notice| format!("{:?}", notice.event).contains("WMM.COF")),
        "{notices:?}"
    );
}
