//! Tests for SPEC-0126 in the pipeline: from sentences and messages to the alert.

use engine_api::{Alert, Priority};

use super::*;

const KIND: &str = "gnss.datum-not-wgs84";

fn alerts(p: &Pipeline) -> Vec<Alert> {
    p.alerts()
        .load()
        .iter()
        .filter(|a| a.identity.kind == KIND)
        .cloned()
        .collect()
}

fn dtm(name: &str) -> Vec<u8> {
    sentence(&format!("GPDTM,{name},,0.0,N,0.0,E,0.0,W84"))
}

// Criteria 1 and 10.
#[test]
fn a_dtm_of_another_datum_warns_and_the_position_stays() {
    let mut p = pipeline(&["gps"]);
    line(&mut p, 0, 1000, dtm("P90"));
    line(&mut p, 0, 1000, gll());
    p.tick(ms(1100));
    let found = alerts(&p);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].priority, Priority::Caution);
    assert_eq!(
        found[0].identity.subject,
        Subject::Source("nmea0183:gps:GPDTM".into())
    );
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:gps:GPGLL"));
    assert_eq!(p.statuses()[0].used, 2);
}

// Criterion 3.
#[test]
fn a_pgrmm_of_another_datum_warns() {
    let mut p = pipeline(&["gps"]);
    line(&mut p, 0, 1000, sentence("PGRMM,NAD83"));
    p.tick(ms(1100));
    assert_eq!(alerts(&p).len(), 1);
}

// Criterion 2.
#[test]
fn a_129044_of_another_datum_warns() {
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    let message = b"A173321.107 23FF6 1F814 5039302010270000000000000000000057383420";
    line(&mut p, 0, 1000, message.to_vec());
    p.tick(ms(1100));
    let found = alerts(&p);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].details.text.as_deref(), Some("P90"));
}

// Criterion 8, through the tick of the pipeline.
#[test]
fn a_silent_datum_is_unknown() {
    let mut p = pipeline(&["gps"]);
    line(&mut p, 0, 1000, dtm("P90"));
    p.tick(ms(1100));
    p.tick(ms(302_000));
    assert_eq!(alerts(&p)[0].condition, Condition::Unknown);
}

// Criterion 9.
#[test]
fn taking_the_connection_away_ends_the_datum_caution() {
    let mut p = pipeline(&["gps"]);
    line(&mut p, 0, 1000, dtm("P90"));
    p.tick(ms(1100));
    p.remove(0);
    p.tick(ms(1200));
    assert_eq!(alerts(&p)[0].condition, Condition::Ended);
}

// Criterion 9: an address claim renames the device.
#[test]
fn an_address_claim_that_renames_the_sender_ends_the_datum_caution() {
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    let message = b"A173321.107 23FF6 1F814 5039302010270000000000000000000057383420";
    line(&mut p, 0, 1000, message.to_vec());
    p.tick(ms(1100));
    line(&mut p, 0, 1200, n2k(60_928, 8, &[("uniqueNumber", 7)]));
    p.tick(ms(1300));
    assert_eq!(alerts(&p)[0].condition, Condition::Ended);
}
