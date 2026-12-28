//! SPEC-0181, criteria 7 to 10.
#![allow(clippy::unwrap_used)]

use engine_api::{Alert, Condition, Satellite, SatelliteSystem, SkyReport};

use super::*;

const GPS: &str = "nmea0183:gps1:GPGSV";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn satellite(system: SatelliteSystem, number: u16, snr: f64) -> Satellite {
    Satellite {
        system: Some(system),
        number,
        elevation: None,
        azimuth: None,
        snr_db: Some(snr),
        used: None,
    }
}

fn in_view(set: &str, satellites: Vec<Satellite>) -> SkyReport {
    SkyReport::InView {
        set: set.to_owned(),
        satellites,
    }
}

#[derive(Default)]
struct Watch {
    receivers: Receivers,
    alerts: Alerts,
}

impl Watch {
    fn sky(&mut self, report: SkyReport, at: u64) {
        self.receivers.sky(&SourceId::new(GPS), report, secs(at));
        self.receivers.tick(secs(at));
    }

    fn text(&mut self, source: &str, text: &str, at: u64) {
        let source = SourceId::new(source);
        self.receivers
            .text(&source, text, &mut self.alerts, secs(at));
        self.receivers.tick(secs(at));
    }

    fn list(&self) -> Vec<Receiver> {
        self.receivers.cell().load().to_vec()
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }
}

#[test]
fn the_sets_of_a_device_are_merged_and_each_replaces_only_itself() {
    use SatelliteSystem::{Glonass, Gps};
    let mut watch = Watch::default();
    watch.sky(
        in_view(
            "GP1",
            vec![satellite(Gps, 3, 30.0), satellite(Gps, 5, 10.0)],
        ),
        1,
    );
    watch.sky(in_view("GL1", vec![satellite(Glonass, 70, 20.0)]), 2);
    watch.sky(in_view("GP6", vec![satellite(Gps, 3, 40.0)]), 3);
    let list = watch.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].device.as_str(), "nmea0183:gps1:");
    let seen: Vec<_> = list[0]
        .satellites
        .iter()
        .map(|s| (s.number, s.snr_db))
        .collect();
    assert_eq!(seen, [(3, Some(40.0)), (5, Some(10.0)), (70, Some(20.0))]);
    assert_eq!(list[0].satellites[0].used, None);
}

#[test]
fn used_satellites_are_marked_by_system_or_number_range() {
    use SatelliteSystem::{Galileo, Glonass, Gps};
    let mut watch = Watch::default();
    watch.sky(
        in_view("GP", vec![satellite(Gps, 3, 1.0), satellite(Gps, 5, 1.0)]),
        1,
    );
    watch.sky(in_view("GL", vec![satellite(Glonass, 70, 1.0)]), 1);
    watch.sky(in_view("GA", vec![satellite(Galileo, 3, 1.0)]), 1);
    watch.sky(
        SkyReport::Used {
            system: None,
            numbers: vec![3, 70],
        },
        2,
    );
    let used: Vec<_> = watch.list()[0]
        .satellites
        .iter()
        .map(|s| (s.system, s.number, s.used))
        .collect();
    assert_eq!(
        used,
        [
            (Some(Gps), 3, Some(true)),
            (Some(Gps), 5, Some(false)),
            (Some(Glonass), 70, Some(true)),
            (Some(Galileo), 3, Some(false)),
        ]
    );
}

#[test]
fn a_list_not_heard_for_ten_seconds_is_dropped() {
    let mut watch = Watch::default();
    watch.sky(
        in_view("GP", vec![satellite(SatelliteSystem::Gps, 1, 1.0)]),
        1,
    );
    watch.receivers.tick(secs(11));
    assert_eq!(watch.list().len(), 1);
    watch.receivers.tick(secs(12));
    assert!(watch.list().is_empty());
}

#[test]
fn an_antenna_fault_is_a_caution_until_it_is_well() {
    let source = "nmea0183:gps1:GPTXT";
    for fault in [
        "ANTENNA OPEN",
        "antenna short",
        "ANTSTATUS=OPEN",
        "AntStatus=Short",
    ] {
        let mut watch = Watch::default();
        watch.text(source, fault, 1);
        watch.text(source, fault, 2);
        let alerts = watch.alerts();
        assert_eq!(alerts.len(), 1, "{fault}");
        assert_eq!(alerts[0].identity.kind, ANTENNA_KIND);
        assert_eq!(alerts[0].condition, Condition::Active);
        assert_eq!(alerts[0].details.text.as_deref(), Some(fault));
        watch.text(source, "ANTSTATUS=OK", 3);
        assert_eq!(watch.alerts()[0].condition, Condition::Ended);
    }
}

#[test]
fn a_lost_connection_makes_the_fault_unknown() {
    let mut watch = Watch::default();
    watch.text("nmea0183:gps1:GPTXT", "ANTENNA OPEN", 1);
    watch.receivers.tick(secs(3600));
    assert_eq!(watch.alerts()[0].condition, Condition::Active);
    watch.receivers.lost(
        &["nmea0183:gps1:".to_owned()],
        &mut watch.alerts,
        secs(3601),
    );
    assert_eq!(watch.alerts()[0].condition, Condition::Unknown);
}

#[test]
fn another_text_is_kept_for_a_day_and_raises_nothing() {
    let mut watch = Watch::default();
    watch.text("nmea0183:gps1:GPTXT", "u-blox AG", 1);
    watch.text("nmea0183:gps1:GPTXT", "u-blox AG", 2);
    let list = watch.list();
    assert_eq!(list[0].messages.len(), 1);
    assert_eq!(list[0].messages[0].heard, secs(2));
    assert!(watch.alerts().is_empty());
    watch.receivers.tick(secs(2 + 24 * 3600 + 1));
    assert!(watch.list().is_empty());
}

#[test]
fn the_limits_hold() {
    use SatelliteSystem::Gps;
    let mut watch = Watch::default();
    let many = (0..200).map(|n| satellite(Gps, n, 1.0)).collect();
    watch.sky(in_view("GP", many), 1);
    assert_eq!(watch.list()[0].satellites.len(), MAX_SATELLITES);
    for n in 0..20 {
        watch.text("nmea0183:gps1:GPTXT", &format!("message {n}"), 2 + n);
    }
    assert_eq!(watch.list()[0].messages.len(), MAX_MESSAGES);
    assert_eq!(watch.list()[0].messages[0].text.as_ref(), "message 12");
    for n in 0..20 {
        watch.text(&format!("nmea0183:gps{n}x:GPTXT"), "hello", 30);
    }
    watch.receivers.tick(secs(40));
    assert_eq!(watch.list().len(), MAX_DEVICES);
}

// A device heard of only by its used list keeps it, and is not listed until it has satellites.
#[test]
fn a_used_list_that_comes_first_marks_the_satellites_that_follow() {
    let mut watch = Watch::default();
    watch.sky(
        SkyReport::Used {
            system: Some(SatelliteSystem::Gps),
            numbers: vec![1],
        },
        1,
    );
    watch.receivers.tick(secs(2));
    assert!(watch.list().is_empty());
    watch.sky(
        in_view("GP", vec![satellite(SatelliteSystem::Gps, 1, 1.0)]),
        3,
    );
    watch.receivers.tick(secs(4));
    assert_eq!(watch.list()[0].satellites[0].used, Some(true));
}

#[test]
fn antenna_ok_ends_the_fault_too() {
    let mut watch = Watch::default();
    watch.text("nmea0183:gps1:GPTXT", "ANTENNA OPEN", 1);
    watch.text("nmea0183:gps1:GPTXT", "ANTENNA OK", 2);
    assert_eq!(watch.alerts()[0].condition, Condition::Ended);
}
