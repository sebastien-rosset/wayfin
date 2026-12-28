//! SPEC-0148 criterion 6: a newer model in the data directory.

use std::path::PathBuf;

use engine_api::Magnetic;
use geodesy::magnetic::{Date, Model, Models};

use super::*;

fn text(epoch: f64, name: &str) -> String {
    let mut text = format!("{epoch:.1} {name} 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            text.push_str(&format!("{n} {m} 0 0 0 0\n"));
        }
    }
    text + "999999\n"
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("magnetic-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn built_in() -> Models {
    let model = Model::read(text(2025.0, "BUILT-IN").as_bytes()).expect("a model");
    Models::default().with(model)
}

/// The model of a date after every epoch here: the newest.
fn name(found: &(Models, Option<String>)) -> Option<&str> {
    let late = Date::from_year(2040.0).expect("a date");
    found.0.on(late).map(Model::name)
}

#[test]
fn a_file_no_older_than_the_built_in_model_replaces_it() {
    let data = folder("newer");
    let absent = load(&data, built_in());
    assert_eq!(name(&absent), Some("BUILT-IN"));
    assert_eq!(absent.1, None);
    for epoch in [2025.0, 2030.0] {
        std::fs::write(data.join(FILE), text(epoch, "NEWER")).expect("written");
        let found = load(&data, built_in());
        assert_eq!(name(&found), Some("NEWER"));
        assert_eq!(found.1, None);
    }
    assert_eq!(name(&load(&data, Models::default())), Some("NEWER"));
}

#[test]
fn an_earlier_release_or_bad_file_is_said_and_the_built_in_model_stays() {
    let data = folder("older");
    let too_long = "x".repeat(2_000_000);
    let earlier = text(2025.0, "OLDER").replace("01/01/2025", "01/01/2024");
    for content in [earlier, "nonsense".to_owned(), too_long] {
        std::fs::write(data.join(FILE), content).expect("written");
        let found = load(&data, built_in());
        assert_eq!(name(&found), Some("BUILT-IN"));
        assert!(found.1.expect("a problem").starts_with(FILE));
    }
}

// Criterion 16.
#[test]
fn of_two_files_the_newer_and_then_the_finer_one_is_used() {
    let data = folder("two");
    let high = include_str!("../../../geodesy/data/WMMHR.COF");
    std::fs::write(data.join(HIGH_FILE), high).expect("written");
    // The same epoch as the built-in model: the finer one is used, also beside a degree 12 file.
    assert_eq!(name(&load(&data, built_in())), Some("WMMHR-2025"));
    std::fs::write(data.join(FILE), text(2025.0, "COARSE")).expect("written");
    assert_eq!(name(&load(&data, built_in())), Some("WMMHR-2025"));
    // A newer model wins over a finer one.
    std::fs::write(data.join(FILE), text(2030.0, "NEXT")).expect("written");
    assert_eq!(name(&load(&data, built_in())), Some("NEXT"));
    // A built-in model finer than a file of its epoch stays.
    std::fs::write(data.join(FILE), text(2025.0, "COARSE")).expect("written");
    std::fs::remove_file(data.join(HIGH_FILE)).expect("removed");
    let fine = Model::read(high.as_bytes()).expect("a model");
    let fine = Models::default().with(fine);
    assert_eq!(name(&load(&data, fine)), Some("WMMHR-2025"));
}

#[test]
fn a_file_up_to_the_limit_is_read_and_a_longer_one_is_refused() {
    let data = folder("limit");
    let most = usize::try_from(MOST_BYTES).expect("a length");
    for (length, wanted, said) in [(most, "NEWER", false), (most + 1, "BUILT-IN", true)] {
        let mut content = text(2025.0, "NEWER");
        content.push_str(&" ".repeat(length - content.len()));
        std::fs::write(data.join(FILE), content).expect("written");
        let found = load(&data, built_in());
        assert_eq!(name(&found), Some(wanted), "{length} bytes");
        assert_eq!(found.1.is_some(), said, "{length} bytes");
    }
}

#[test]
fn only_the_instruments_setting_puts_them_first() {
    assert!(model_first(None));
    assert!(model_first(Some("model")));
    assert!(!model_first(Some("instruments")));
}

// Criterion 17: a model for later years does not take the years before it from the built-in one.
#[test]
fn each_date_is_answered_by_the_model_of_its_years() {
    let next = Model::read(text(2030.0, "NEXT").as_bytes()).expect("a model");
    let in_force = InForce::new((
        Models::built_in().expect("the built-in models").with(next),
        None,
    ));
    let on = |year| {
        let date = Date::from_year(year).expect("a date");
        in_force.model(date).expect("a model").name
    };
    assert_eq!(on(2027.0), "WMM-2025");
    assert_eq!(on(2030.5), "NEXT");
}

mod update;
