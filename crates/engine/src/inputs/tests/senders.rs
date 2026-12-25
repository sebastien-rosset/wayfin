//! Tests for SPEC-0115 in the pipeline: the senders of one connection.

use super::*;

fn line_from(pipeline: &mut Pipeline, last: u8, millis: u64, bytes: Vec<u8>) {
    pipeline.handle(&Event::Line {
        connection: 0,
        at: Duration::from_millis(millis),
        sender: Some(std::net::IpAddr::from([10, 0, 0, last])),
        bytes,
    });
}

/// SPEC-0115, criteria 3 and 10.
#[test]
fn two_senders_of_a_connection_are_two_sources_and_both_go_with_it() {
    let mut p = pipeline(&["wifi"]);
    line_from(&mut p, 5, 1000, gll());
    line_from(&mut p, 7, 1001, gll());
    p.tick(ms(1100));
    let key = Key::own(POSITION).expect("path");
    let names: Vec<String> = p
        .cell()
        .load()
        .sources(&key, ms(1100))
        .into_iter()
        .map(|s| s.source.as_str().to_owned())
        .collect();
    assert_eq!(
        names,
        ["nmea0183:wifi:GPGLL", "nmea0183:wifi:10-0-0-7/GPGLL"]
    );
    p.remove(0);
    p.tick(ms(1200));
    assert_eq!(selected(&p), None);
}

/// SPEC-0115, criterion 9.
#[test]
fn a_ninth_sender_is_counted() {
    let mut p = pipeline(&["wifi"]);
    for n in 1..=9 {
        line_from(&mut p, n, 1000, gll());
    }
    assert_eq!(p.statuses()[0].crowded, 1);
}

/// SPEC-0115, criterion 9.
#[test]
fn the_values_of_a_sender_that_made_room_are_withdrawn() {
    let mut p = pipeline(&["wifi"]);
    for n in 1..=8 {
        line_from(&mut p, n, 1_000, gll());
    }
    for n in [1, 3, 4, 5, 6, 7, 8] {
        line_from(&mut p, n, 30_000, gll());
    }
    line_from(&mut p, 9, 62_000, gll());
    p.tick(ms(62_100));
    let key = Key::own(POSITION).expect("path");
    let sources = p.cell().load().sources(&key, ms(62_100));
    let health = |name: &str| {
        sources
            .iter()
            .find(|s| s.source.as_str() == name)
            .map(|s| s.health)
    };
    assert_eq!(
        health("nmea0183:wifi:10-0-0-2/GPGLL"),
        Some(SourceHealth::NoValidData)
    );
    assert_eq!(
        health("nmea0183:wifi:10-0-0-9/GPGLL"),
        Some(SourceHealth::Good)
    );
    assert_eq!(p.statuses()[0].crowded, 0);
}

// --- SPEC-0115 with SPEC-0112: the warnings of one gateway are not another's ------------------------

fn engine_status(bits: u64) -> Vec<u8> {
    n2k(
        127_489,
        26,
        &[
            ("instance", 0),
            ("discreteStatus1", bits),
            ("discreteStatus2", 0),
        ],
    )
}

#[test]
fn two_gateways_on_one_port_keep_their_engine_warnings_apart() {
    use engine_api::Condition::{Active, Ended};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    line_from(&mut p, 5, 1000, engine_status(0b10));
    line_from(&mut p, 7, 1001, engine_status(0b10));
    line_from(&mut p, 7, 1100, engine_status(0));
    p.tick(ms(1100));
    let mut conditions: Vec<_> = warnings(&p).into_iter().map(|w| w.1).collect();
    conditions.sort_by_key(|&c| c == Ended);
    assert_eq!(conditions, [Active, Ended]);
}

#[test]
fn a_renamed_devices_warning_is_not_ended_by_another_gateway() {
    use engine_api::Condition::Unknown;
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    line_from(&mut p, 5, 900, engine_status(0));
    line_from(&mut p, 7, 1000, engine_status(0b10));
    line_from(&mut p, 7, 1100, n2k(60_928, 8, &[("uniqueNumber", 7)]));
    line_from(&mut p, 5, 1200, engine_status(0));
    p.tick(ms(1200));
    assert_eq!(
        warnings(&p),
        [("engine.over-temperature".to_owned(), Unknown)]
    );
}

// --- SPEC-0115 with SPEC-0111: the alerts of one gateway's devices are not another's ------------------

fn device_alert(state: u64) -> Vec<u8> {
    n2k(
        126_983,
        28,
        &[
            ("alertType", 2),
            ("alertId", 9),
            ("alertState", state),
            ("dataSourceNetworkIdName", 7),
        ],
    )
}

fn device_conditions(p: &Pipeline) -> Vec<engine_api::Condition> {
    p.alerts()
        .load()
        .iter()
        .filter(|a| a.identity.kind == "device.alert")
        .map(|a| a.condition)
        .collect()
}

#[test]
fn two_gateways_on_one_port_keep_their_device_alerts_apart() {
    use engine_api::Condition::{Active, Ended};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    line_from(&mut p, 5, 1000, device_alert(2));
    line_from(&mut p, 7, 1001, device_alert(2));
    line_from(&mut p, 7, 1100, device_alert(1));
    p.tick(ms(1100));
    let mut conditions = device_conditions(&p);
    conditions.sort_by_key(|&c| c == Ended);
    assert_eq!(conditions, [Active, Ended]);
}

#[test]
fn a_renamed_devices_alert_is_not_ended_by_another_gateway() {
    use engine_api::Condition::{Active, Unknown};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    line_from(&mut p, 5, 900, device_alert(1));
    line_from(&mut p, 7, 1000, device_alert(2));
    line_from(&mut p, 7, 1100, n2k(60_928, 8, &[("uniqueNumber", 7)]));
    line_from(&mut p, 5, 1200, device_alert(2));
    p.tick(ms(1200));
    let mut conditions = device_conditions(&p);
    conditions.sort_by_key(|&c| c == Active);
    assert_eq!(conditions, [Unknown, Active]);
}
