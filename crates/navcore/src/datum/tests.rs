//! Tests for SPEC-0126: positions that are not in WGS84. Manual clock.

use engine_api::{Alert, Change, Condition, Monotonic, Priority, SourceId, Subject};

use super::*;
use crate::alerts::Alerts;

const GPS: &str = "nmea0183:gps:GPDTM";
const OTHER: &str = "nmea0183:plotter:GPDTM";

fn s(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn report(source: &str, name: &str) -> DatumReport {
    DatumReport {
        source: SourceId::new(source),
        name: name.to_owned(),
        latitude_offset: None,
        longitude_offset: None,
        altitude_offset: None,
    }
}

fn found(alerts: &Alerts) -> Vec<Alert> {
    alerts.cell().load().to_vec()
}

fn conditions(alerts: &Alerts) -> Vec<Condition> {
    found(alerts).iter().map(|a| a.condition).collect()
}

// Criteria 1 and 3.
#[test]
fn another_datum_is_one_caution_however_often_it_is_named() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    let mut said = report(GPS, "P90");
    said.latitude_offset = Some(0.001);
    said.longitude_offset = Some(-0.002);
    said.altitude_offset = Some(3.5);
    datums.take(said.clone(), &mut alerts, s(1));
    datums.take(said, &mut alerts, s(2));
    let all = found(&alerts);
    assert_eq!(all.len(), 1, "{all:?}");
    let alert = &all[0];
    assert_eq!(alert.identity.kind, KIND);
    assert_eq!(alert.identity.subject, Subject::Source(GPS.into()));
    assert_eq!(alert.identity.origin, ORIGIN);
    assert_eq!(alert.priority, Priority::Caution);
    assert_eq!(alert.details.text.as_deref(), Some("P90"));
    assert_eq!(
        alert.details.values,
        [
            ("latitudeOffset".into(), 0.001),
            ("longitudeOffset".into(), -0.002),
            ("altitudeOffset".into(), 3.5),
        ]
    );
    let changes: Vec<Change> = alerts
        .drain_transitions()
        .iter()
        .map(|t| t.change)
        .collect();
    assert_eq!(changes, [Change::Raised]);
}

// Criterion 4.
#[test]
fn the_names_of_wgs84_raise_nothing() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    for name in ["W84", "W840", "WGS 84", "WGS84", "wgs 84", "w84"] {
        datums.take(report(GPS, name), &mut alerts, s(1));
    }
    assert_eq!(found(&alerts), []);
}

// Decision 3.
#[test]
fn every_other_name_is_another_datum() {
    for name in ["W72", "NAD83", "999", "WGS 72", "W8412", "WGS 842", "x"] {
        let mut datums = Datums::default();
        let mut alerts = Alerts::default();
        datums.take(report(GPS, name), &mut alerts, s(1));
        assert_eq!(found(&alerts).len(), 1, "{name}");
    }
}

// Criterion 5.
#[test]
fn an_empty_name_changes_nothing() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    datums.take(report(GPS, "  "), &mut alerts, s(1));
    assert_eq!(found(&alerts), []);
    datums.take(report(GPS, "P90"), &mut alerts, s(2));
    datums.take(report(GPS, ""), &mut alerts, s(3));
    assert_eq!(conditions(&alerts), [Condition::Active]);
}

// Criteria 6 and 7.
#[test]
fn it_ends_when_the_same_sender_names_wgs84() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    datums.take(report(GPS, "P90"), &mut alerts, s(1));
    datums.take(report(OTHER, "W84"), &mut alerts, s(2));
    assert_eq!(conditions(&alerts), [Condition::Active]);
    datums.take(report(OTHER, "W72"), &mut alerts, s(3));
    assert_eq!(found(&alerts).len(), 2);
    datums.take(report(GPS, "W84"), &mut alerts, s(4));
    assert_eq!(conditions(&alerts), [Condition::Ended, Condition::Active]);
}

// Criterion 8.
#[test]
fn a_sender_silent_about_its_datum_for_five_minutes_is_unknown() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    datums.take(report(GPS, "P90"), &mut alerts, s(10));
    datums.tick(&mut alerts, s(310));
    assert_eq!(conditions(&alerts), [Condition::Active]);
    datums.tick(&mut alerts, s(311));
    assert_eq!(conditions(&alerts), [Condition::Unknown]);
    datums.take(report(GPS, "P90"), &mut alerts, s(400));
    assert_eq!(conditions(&alerts), [Condition::Active]);
}

// Criterion 9.
#[test]
fn taking_the_sender_away_ends_it() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    datums.take(report(GPS, "P90"), &mut alerts, s(1));
    datums.take(report(OTHER, "P90"), &mut alerts, s(1));
    datums.withdraw(&["nmea0183:gps:".to_owned()], &mut alerts, s(2));
    assert_eq!(conditions(&alerts), [Condition::Ended, Condition::Active]);
}

// Criterion 11.
#[test]
fn a_sender_beyond_the_limit_is_left_out_until_one_ends() {
    let mut datums = Datums::default();
    let mut alerts = Alerts::default();
    let name = |n: usize| format!("nmea0183:c{n}:GPDTM");
    for n in 0..=MAX_SENDERS {
        datums.take(report(&name(n), "P90"), &mut alerts, s(1));
    }
    assert_eq!(found(&alerts).len(), MAX_SENDERS);
    datums.take(report(&name(0), "W84"), &mut alerts, s(2));
    datums.take(report(&name(MAX_SENDERS), "P90"), &mut alerts, s(3));
    let live = conditions(&alerts)
        .into_iter()
        .filter(|c| *c == Condition::Active)
        .count();
    assert_eq!(live, MAX_SENDERS);
}
