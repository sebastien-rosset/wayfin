//! SPEC-0139, criteria 1 to 3: what a statement says beside its value.

use std::time::Duration;

use engine_api::{Basis, Content, Context, Statement, Valid};

use crate::mapping::{Origin, ROWS, n2k};
use crate::n2k::stream::GatewayFormat;
use crate::nmea0183::checksum;
use crate::receive::{Gateway, Received, receive};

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

/// A path that is computed must be one that a row fills, or the list has a spelling mistake.
#[test]
fn every_computed_path_is_a_path_of_a_row() {
    for path in super::COMPUTED {
        let filled =
            ROWS.iter().any(|row| row.path == path) || n2k::ROWS.iter().any(|row| row.path == path);
        assert!(filled, "{path}");
    }
}
