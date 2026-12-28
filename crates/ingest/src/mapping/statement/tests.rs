//! SPEC-0139, criteria 1 to 3: what a statement says beside its value.

use std::time::Duration;

use engine_api::{Basis, Content, Context, Statement, Valid};

use crate::mapping::{Origin, ROWS, n2k};
use crate::n2k::stream::GatewayFormat;
use crate::nmea0183::checksum;
use crate::receive::{Gateway, Received, Sentences, receive};

fn said(body: &str) -> Vec<Statement> {
    let line = format!("${body}*{:02X}", checksum(body));
    receive(line.as_bytes(), &Origin::new("gps1")).unwrap_or_default()
}

/// 12:35:19 on 23 March 1994 is day 8847.
const DAY: u32 = 8847;
const TIME: f64 = 45_319.0;

#[test]
fn a_sentence_with_a_date_and_time_gives_both() {
    let got = said("GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A");
    assert!(!got.is_empty());
    for statement in got {
        assert_eq!(statement.subject, Context::SelfVessel);
        assert_eq!(statement.valid, Valid::new(Some(DAY), Some(TIME)));
    }
}

#[test]
fn a_void_sentence_still_says_when() {
    let got = said("GPRMC,123519,V,,,,,,,230394,,,N");
    assert!(!got.is_empty());
    for statement in got {
        assert!(matches!(statement.content, Content::NoValidData { .. }));
        assert_eq!(statement.valid, Valid::new(Some(DAY), Some(TIME)));
    }
}

#[test]
fn a_sentence_with_only_a_time_gives_no_date_and_one_without_gives_none() {
    let timed = said("GPGLL,4807.038,N,01131.000,E,123519,A,A");
    assert!(!timed.is_empty());
    for statement in timed {
        assert_eq!(statement.valid, Valid::new(None, Some(TIME)));
    }
    let untimed = said("HEHDT,123.4,T");
    assert!(!untimed.is_empty());
    for statement in untimed {
        assert_eq!(statement.valid, None);
    }
}

/// Number 129029, a fix, from address 35: day 20 000 at noon, as an Actisense gateway sends it.
#[test]
fn an_nmea_2000_message_with_a_date_and_time_gives_them() {
    let mut gateway = Gateway::new(Origin::new("bus"), GatewayFormat::ActisenseAscii);
    let line = b"A173321.107 23FF3 1F805 01204E00CCBF19000030F4744DA906000006BE76B011EF000000000000000010FC086400C8000000000000";
    let Ok(Received::Values(got)) = gateway.receive(Duration::ZERO, line) else {
        panic!("values");
    };
    assert!(!got.is_empty());
    for statement in got {
        assert_eq!(statement.valid, Valid::new(Some(20_000), Some(43_200.0)));
    }
}

#[test]
fn what_an_instrument_works_out_is_computed_and_the_rest_is_measured() {
    let wind = said("WIMWV,045.0,T,10.0,N,A");
    assert!(!wind.is_empty());
    assert!(wind.iter().all(|s| s.basis == Basis::Computed), "{wind:?}");
    let apparent = said("WIMWV,045.0,R,10.0,N,A");
    assert!(!apparent.is_empty());
    assert!(apparent.iter().all(|s| s.basis == Basis::Measured));
}

#[test]
fn an_offset_or_a_deviation_that_the_mapping_adds_is_computed() {
    let basis = |body: &str, path: &str| {
        said(body)
            .into_iter()
            .find(|s| s.content.path().is_some_and(|p| p.as_str() == path))
            .map(|s| s.basis)
    };
    let surface = "environment.depth.belowSurface";
    assert_eq!(basis("SDDPT,3.0,0.5", surface), Some(Basis::Computed));
    let kep = "PSKPDPT,0002.5,+01.0,0010,9,03,FWD";
    assert_eq!(basis(kep, surface), Some(Basis::Computed));
    assert_eq!(basis("SDDBS,,f,3.0,M,,F", surface), Some(Basis::Measured));
    let heading = "navigation.headingMagnetic";
    assert_eq!(basis("HCHDG,101.5,1.0,E,,", heading), Some(Basis::Computed));
    assert_eq!(basis("HCHDG,101.5,,,,", heading), Some(Basis::Measured));
    assert_eq!(basis("HCHDM,101.5,M", heading), Some(Basis::Measured));
}

/// Every path of the two tables, so that a new one is a choice made here.
#[test]
fn the_computed_paths_of_the_tables_are_these_and_the_rest_are_measured() {
    let paths: std::collections::BTreeSet<&str> = ROWS
        .iter()
        .map(|row| row.path)
        .chain(n2k::ROWS.iter().map(|row| row.path))
        .collect();
    let computed: Vec<&str> = paths
        .into_iter()
        .filter(|path| super::computed(path, &super::Carried::default()))
        .collect();
    let mut expected = super::COMPUTED.to_vec();
    expected.sort_unstable();
    assert_eq!(computed, expected);
}

/// The paths with an instance are filled outside the tables.
#[test]
fn what_an_engine_or_a_battery_monitor_estimates_is_computed() {
    let computed = |path| super::computed(path, &super::Carried::default());
    assert!(computed("propulsion.0.engineLoad"));
    assert!(computed("propulsion.1.fuel.rate"));
    assert!(computed("electrical.batteries.0.capacity.stateOfCharge"));
    assert!(computed("electrical.batteries.0.capacity.timeRemaining"));
    assert!(!computed("propulsion.0.revolutions"));
    assert!(!computed("electrical.batteries.0.voltage"));
}

/// Words and values that are taken back from another sentence did not come with this one's time.
#[test]
fn what_is_taken_back_from_another_sentence_has_no_time() {
    let mut lines = Sentences::new(Origin::new("gps1"));
    let mut say = |body: &str| {
        let line = format!("${body}*{:02X}", checksum(body));
        match lines.receive(Duration::ZERO, line.as_bytes()) {
            Ok(Received::Values(said)) => said,
            other => panic!("{line}: {other:?}"),
        }
    };
    say("GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A");
    let got = say("GPGGA,123520,4807.038,N,01131.000,E,6,08,0.9,545.4,M,46.9,M,,");
    let (own, other): (Vec<_>, Vec<_>) = got
        .into_iter()
        .partition(|s| s.source.as_str().ends_with("GGA"));
    assert!(!other.is_empty());
    assert!(other.iter().all(|s| s.valid.is_none()), "{other:?}");
    assert!(own.iter().all(|s| s.valid.is_some()), "{own:?}");
}

#[test]
fn a_distance_log_gives_the_time_it_carries() {
    let mut gateway = Gateway::new(Origin::new("bus"), GatewayFormat::ActisenseAscii);
    // Number 128275: day 20 000 at noon, then the two distances.
    let line = b"A173321.107 23FF6 1F513 204E00CCBF19A086010010270000";
    let Ok(Received::Values(got)) = gateway.receive(Duration::ZERO, line) else {
        panic!("values");
    };
    assert!(!got.is_empty());
    for statement in got {
        assert_eq!(statement.valid, Valid::new(Some(20_000), Some(43_200.0)));
    }
}
