//! SPEC-0297, criteria 1 to 4.

use engine_api::{When, utc_millis};
use proptest::prelude::*;

use super::{Painted, drawn, made, point, request};
use crate::model::{Attribute, Class, Code, Values};
use crate::pieces::Shape;
use crate::portray::instructions;

/// A buoy with the attributes, in a picture of the day.
fn picture(attributes: &[(&str, &str)], day: &str) -> Painted {
    let mut feature = made(
        Class::Other,
        "SpecialPurposeGeneralBuoy",
        Shape::Point(point(2.0, 0.5)),
        Values::default(),
    );
    feature.record.attributes = attributes
        .iter()
        .map(|&(name, text)| Attribute {
            code: Code::Name(name.into()),
            text: text.to_owned(),
            national: false,
        })
        .collect();
    let mut request = request();
    request.at = utc_millis(&format!("{day}T12:00:00Z")).map(engine_api::When::Utc);
    drawn(&[feature], &request).unwrap()
}

fn there(attributes: &[(&str, &str)], day: &str) -> bool {
    let picture = picture(attributes, day);
    assert_eq!(picture.rules_failed, 0);
    let left_out = picture.left_out.get("Date").copied();
    match picture.features_drawn {
        0 => assert_eq!(left_out, Some(1)),
        _ => assert_eq!(left_out, None),
    }
    picture.features_drawn == 1
}

/// SPEC-0297, criteria 1 and 3.
#[test]
fn fixed_dates_bound_a_feature() {
    let both = [
        ("fixedDateRange.dateStart", "20270301"),
        ("fixedDateRange.dateEnd", "20270331"),
    ];
    for (day, shown) in [
        ("2027-02-28", false),
        ("2027-03-01", true),
        ("2027-03-31", true),
        ("2027-04-01", false),
    ] {
        assert_eq!(there(&both, day), shown, "{day}");
    }
    let from = [("fixedDateRange.dateStart", "20270301")];
    assert!(!there(&from, "2027-02-28"));
    assert!(there(&from, "2030-01-01"));
    let until = [("fixedDateRange.dateEnd", "20270331")];
    assert!(there(&until, "2020-01-01"));
    assert!(!there(&until, "2027-04-01"));
}

/// SPEC-0297, criteria 2 and 3.
#[test]
fn a_season_returns_every_year() {
    let summer = [
        ("periodicDateRange.dateStart", "--0401"),
        ("periodicDateRange.dateEnd", "--1031"),
    ];
    assert!(there(&summer, "2027-06-15"));
    assert!(there(&summer, "2031-10-31"));
    assert!(!there(&summer, "2027-01-01"));
    let winter = [
        ("periodicDateRange.dateStart", "--1101"),
        ("periodicDateRange.dateEnd", "--0331"),
    ];
    assert!(there(&winter, "2027-01-01"));
    assert!(there(&winter, "2027-12-01"));
    assert!(!there(&winter, "2027-06-15"));
}

/// SPEC-0297, criterion 2: S-101 data writes a date with no year as `----MMDD`.
#[test]
fn a_season_written_as_s100_writes_it_is_read() {
    let summer = [
        ("periodicDateRange.dateStart", "----0401"),
        ("periodicDateRange.dateEnd", "----10--"),
    ];
    assert!(there(&summer, "2027-10-31"));
    assert!(!there(&summer, "2027-03-31"));
    assert!(!there(&summer, "2027-11-01"));
}

/// SPEC-0297, criterion 4.
#[test]
fn a_date_that_cannot_be_read_hides_nothing() {
    let damaged = [("fixedDateRange.dateStart", "soon")];
    assert!(there(&damaged, "2027-01-01"));
}

proptest! {
    /// SPEC-0297, criterion 4.
    #[test]
    fn any_dates_are_read_without_a_panic(a in "\\PC*", b in "[-0-9]{0,10}") {
        for (a, b) in [(&a, &b), (&b, &a)] {
            let read = instructions::read(&format!("Date:{a},{b};Date:{b}"));
            let _ = read.in_date(2027, 1, 1);
        }
    }
}

/// Whether a buoy of the summer season is there between two days.
fn between(from: &str, until: &str) -> bool {
    let mut feature = made(
        Class::Other,
        "SpecialPurposeGeneralBuoy",
        Shape::Point(point(2.0, 0.5)),
        Values::default(),
    );
    feature.record.attributes = [
        ("periodicDateRange.dateStart", "--0401"),
        ("periodicDateRange.dateEnd", "--1031"),
    ]
    .iter()
    .map(|&(name, text)| Attribute {
        code: Code::Name(name.into()),
        text: text.to_owned(),
        national: false,
    })
    .collect();
    let mut request = request();
    request.at = utc_millis(&format!("{from}T12:00:00Z")).map(When::Utc);
    request.until = utc_millis(&format!("{until}T12:00:00Z")).map(When::Utc);
    drawn(&[feature], &request).unwrap().features_drawn == 1
}

/// SPEC-0297, criterion 7.
#[test]
fn a_feature_there_on_any_day_of_a_range_is_drawn() {
    assert!(!between("2027-03-01", "2027-03-31"));
    assert!(between("2027-03-01", "2027-04-01"));
    assert!(between("2027-10-31", "2027-12-31"));
    assert!(between("2027-01-01", "2030-01-01"));
    // An end before the start asks for the one day.
    assert!(!between("2027-03-01", "2026-06-01"));
}
