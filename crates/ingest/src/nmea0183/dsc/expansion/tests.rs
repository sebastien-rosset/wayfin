//! Tests for SPEC-0089.

use proptest::prelude::*;

use super::*;
use crate::nmea0183::parse::KNOT;

fn set(code: u8, data: &str) -> DataSet {
    DataSet {
        code: Some(code),
        data: Some(data.to_owned()),
    }
}

fn source(data: &str) -> (PositionSource, Option<Hdop>, Datum) {
    match set(1, data).value() {
        Some(ExpansionValue::PositionSource {
            source,
            hdop,
            datum,
        }) => (source, hdop, datum),
        other => panic!("{data}: {other:?}"),
    }
}

// Criterion 1: the example of M.821-1, section 3.2.
#[test]
fn the_source_hdop_and_datum() {
    assert_eq!(
        source("010000"),
        (PositionSource::DifferentialGps, None, Datum::Wgs84)
    );
    assert_eq!(
        source("021301"),
        (
            PositionSource::Gps,
            Some(Hdop {
                value: 1.3,
                or_more: false
            }),
            Datum::Wgs72
        )
    );
    assert_eq!(
        source("009902"),
        (
            PositionSource::Invalid,
            Some(Hdop {
                value: 9.9,
                or_more: true
            }),
            Datum::Other
        )
    );
    let sources = [
        PositionSource::Invalid,
        PositionSource::DifferentialGps,
        PositionSource::Gps,
        PositionSource::DifferentialLoranC,
        PositionSource::LoranC,
        PositionSource::Glonass,
        PositionSource::Radar,
        PositionSource::Decca,
        PositionSource::OtherSource,
        PositionSource::Code(9),
    ];
    for (code, expected) in sources.into_iter().enumerate() {
        assert_eq!(source(&format!("{code:02}0000")).0, expected);
    }
    assert_eq!(source("020003").2, Datum::Code(3));
}

// Criteria 2 and 3: the example of section 3.3.
#[test]
fn speed_and_persons() {
    assert_eq!(
        set(2, "0124").value(),
        Some(ExpansionValue::Speed(124.0 * KNOT / 10.0))
    );
    assert_eq!(
        set(6, "0012").value(),
        Some(ExpansionValue::PersonsOnBoard(12))
    );
}

// Criterion 4.
#[test]
fn what_does_not_fit_is_not_read() {
    for bad in ["", "01240", "012", "12.4", "01a4", "110", "126"] {
        for code in [1, 2, 6] {
            assert_eq!(set(code, bad).value(), None, "{code} {bad}");
        }
    }
    for code in [0, 3, 4, 5, 7] {
        for data in ["0124", "010000"] {
            assert_eq!(set(code, data).value(), None, "{code}");
        }
    }
    let no_code = DataSet {
        code: None,
        data: Some("0124".to_owned()),
    };
    let no_data = DataSet {
        code: Some(2),
        data: None,
    };
    assert_eq!((no_code.value(), no_data.value()), (None, None));
}

proptest! {
    // Criterion 5.
    #[test]
    fn no_set_panics(code in any::<Option<u8>>(), data in any::<Option<String>>()) {
        let _ = DataSet { code, data }.value();
    }
}
