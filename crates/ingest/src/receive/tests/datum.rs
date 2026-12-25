//! Tests for SPEC-0126: what the messages that name a datum give.

use navcore::datum::DatumReport;

use super::*;

fn told(body: &str) -> Result<Received, Rejection> {
    sentences().receive(at(0), sentence(body).as_bytes())
}

fn datum(received: Result<Received, Rejection>) -> DatumReport {
    match received {
        Ok(Received::Datum(report)) => report,
        other => panic!("{other:?}"),
    }
}

/// A 129044 from address 35 as an Actisense ASCII gateway gives it, whole.
fn message(data: &str) -> Result<Received, Rejection> {
    let line = format!("A173321.107 23FF6 1F814 {data}");
    Gateway::new(origin(), GatewayFormat::ActisenseAscii)
        .receive(Duration::from_secs(1), line.as_bytes())
}

// Criterion 1.
#[test]
fn a_dtm_gives_its_local_datum_and_offsets() {
    let report = datum(told("GPDTM,999,,0.6,N,1.2,W,2.5,W84"));
    assert_eq!(report.source.as_str(), "nmea0183:gps1:GPDTM");
    assert_eq!(report.name, "999");
    let near = |got: Option<f64>, degrees: f64| (got.unwrap() - degrees.to_radians()).abs() < 1e-9;
    assert!(near(report.latitude_offset, 0.01), "{report:?}");
    assert!(near(report.longitude_offset, -0.02), "{report:?}");
    assert_eq!(report.altitude_offset, Some(2.5));
}

// Criterion 3.
#[test]
fn a_pgrmm_gives_its_name() {
    let report = datum(told("PGRMM,NAD83"));
    assert_eq!(report.source.as_str(), "nmea0183:gps1:PGRMM");
    assert_eq!(report.name, "NAD83");
    assert_eq!(report.latitude_offset, None);
}

// Criterion 5.
#[test]
fn a_message_with_no_name_gives_nothing() {
    assert_eq!(told("GPDTM,,,,,,,,W84"), Err(Rejection::NoValues));
    assert_eq!(told("PGRMM,"), Err(Rejection::NoValues));
    assert_eq!(
        message("FFFFFFFFFFFFFF7FFFFFFF7FFFFFFF7FFFFFFFFF"),
        Err(Rejection::NoValues)
    );
}

// Criterion 2.
#[test]
fn a_129044_gives_its_local_datum_and_offsets() {
    // "P90 ", 0.001 degrees north, no longitude or altitude offset, "W84 ".
    let report = datum(message("5039302010270000000000000000000057383420"));
    assert!(
        report.source.as_str().starts_with("nmea2000:")
            && report.source.as_str().ends_with(":35:129044"),
        "{report:?}"
    );
    assert_eq!(report.name, "P90");
    assert!((report.latitude_offset.unwrap() - 0.001_f64.to_radians()).abs() < 1e-9);
    assert_eq!(report.longitude_offset, Some(0.0));
}
