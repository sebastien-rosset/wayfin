#![allow(clippy::unwrap_used)]

use engine_api::{Alert, Condition, Origin, Subject};

use super::*;

const SOUNDER: &str = "nmea2000:bus:abc";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn active(text: Option<&str>) -> DeviceSays {
    DeviceSays::Active {
        priority: Priority::Alarm,
        text: text.map(str::to_owned),
        acknowledged: false,
    }
}

#[derive(Default)]
struct Watch {
    devices: DeviceAlerts,
    alerts: Alerts,
}

impl Watch {
    fn from(&mut self, device: &str, number: u32, says: DeviceSays, at: u64) -> Option<Refused> {
        let report = DeviceReport {
            device: device.to_owned(),
            about: "1/2/0/0/abc".to_owned(),
            number,
            says,
        };
        self.devices.report(report, &mut self.alerts, secs(at))
    }

    fn says(&mut self, says: DeviceSays, at: u64) {
        self.from(SOUNDER, 7, says, at);
    }

    fn list(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }

    fn one(&self) -> Alert {
        let list = self.list();
        assert_eq!(list.len(), 1, "{list:?}");
        list[0].clone()
    }
}

// Criteria 1 and 2.
#[test]
fn an_active_alert_is_one_with_device_number_priority_and_text() {
    let mut watch = Watch::default();
    watch.says(active(Some("Shallow water")), 1);
    watch.says(active(Some("Shallow water")), 2);
    let alert = watch.one();
    assert_eq!(alert.identity.kind, KIND);
    assert_eq!(
        alert.identity.subject,
        Subject::Instance("1/2/0/0/abc".into())
    );
    assert_eq!(
        alert.identity.origin,
        Origin::Device {
            source: SOUNDER.into(),
            id: 7
        }
    );
    assert_eq!(alert.priority, Priority::Alarm);
    assert_eq!(alert.details.text.as_deref(), Some("Shallow water"));
    assert_eq!(alert.details.values[0], ("number".into(), 7.0));
    assert_eq!(watch.alerts.drain_transitions().len(), 1);
    watch.says(active(Some("Very shallow")), 3);
    assert_eq!(watch.one().details.text.as_deref(), Some("Very shallow"));
    // A message without words keeps them.
    watch.says(active(None), 4);
    assert_eq!(watch.one().details.text.as_deref(), Some("Very shallow"));
}

// Criterion 3.
#[test]
fn its_end_ends_it_and_it_stays_until_acknowledged() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    watch.says(DeviceSays::Over, 2);
    assert_eq!(watch.one().condition, Condition::Ended);
    watch.says(DeviceSays::Over, 3);
    assert_eq!(watch.list().len(), 1);
}

// Criterion 4.
#[test]
fn a_silent_or_lost_device_is_unknown_until_heard() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    watch.devices.tick(&mut watch.alerts, secs(60));
    assert_eq!(watch.one().condition, Condition::Active);
    watch.devices.tick(&mut watch.alerts, secs(61));
    assert_eq!(watch.one().condition, Condition::Unknown);
    watch.says(active(None), 62);
    assert_eq!(watch.one().condition, Condition::Active);
    watch
        .devices
        .lost(&["nmea2000:bus:".to_owned()], &mut watch.alerts, secs(63));
    assert_eq!(watch.one().condition, Condition::Unknown);
}

#[test]
fn another_message_of_the_device_keeps_its_alerts_heard() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    watch.from(SOUNDER, 9, DeviceSays::Nothing, 50);
    watch.devices.tick(&mut watch.alerts, secs(70));
    assert_eq!(watch.one().condition, Condition::Active);
}

// Criterion 5.
#[test]
fn a_repeat_does_not_undo_an_acknowledgement_and_the_device_one_is_a_value() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    let id = watch.one().id;
    watch.alerts.acknowledge(id, "crew", secs(2)).unwrap();
    watch.says(active(None), 3);
    assert!(watch.one().acknowledged.is_some());
    let mut theirs = Watch::default();
    theirs.says(
        DeviceSays::Active {
            priority: Priority::Warning,
            text: None,
            acknowledged: true,
        },
        1,
    );
    assert_eq!(theirs.one().acknowledged, None);
    assert_eq!(
        theirs.one().details.values[1],
        ("device_acknowledged".into(), 1.0)
    );
}

// Criterion 6.
#[test]
fn the_words_may_come_before_or_after() {
    let mut before = Watch::default();
    before.says(DeviceSays::Text("Fire".to_owned()), 1);
    assert_eq!(before.list().len(), 0);
    before.says(active(None), 2);
    assert_eq!(before.one().details.text.as_deref(), Some("Fire"));
    let mut after = Watch::default();
    after.says(active(None), 1);
    after.says(DeviceSays::Text("Fire".to_owned()), 2);
    assert_eq!(after.one().details.text.as_deref(), Some("Fire"));
}

// Criterion 8.
#[test]
fn one_device_holds_32_live_alerts_and_is_named_once() {
    let mut watch = Watch::default();
    let mut named = Vec::new();
    for number in 0..40 {
        named.extend(watch.from(SOUNDER, number, active(None), 1));
    }
    assert_eq!(watch.list().len(), MAX_LIVE);
    assert_eq!(named, [Refused::Device(SOUNDER.to_owned())]);
    watch.from("nmea0183:x:II", 1, active(None), 1);
    assert_eq!(watch.list().len(), MAX_LIVE + 1);
}

// Criterion 9.
#[test]
fn a_text_is_cut_and_has_no_control_characters() {
    let mut watch = Watch::default();
    let long = format!("a\u{7}b\n{}", "é".repeat(300));
    watch.says(active(Some(&long)), 1);
    let kept = watch.one().details.text.unwrap();
    assert_eq!(kept.chars().count(), MAX_TEXT);
    assert!(kept.starts_with("abé"), "{kept}");
}

#[test]
fn a_renamed_device_leaves_no_second_alert_once_it_speaks_again() {
    let mut watch = Watch::default();
    watch.from("nmea2000:bus:12", 7, active(None), 1);
    watch
        .devices
        .renamed(&["nmea2000:bus:12:".to_owned()], &mut watch.alerts, secs(2));
    watch.from("nmea2000:bus:abc", 7, active(None), 3);
    let live: Vec<_> = watch
        .list()
        .into_iter()
        .filter(|a| a.condition != Condition::Ended)
        .collect();
    assert_eq!(live.len(), 1);
}

// A connection that dropped is no rename: another device ends nothing of this one.
#[test]
fn after_a_drop_no_other_device_ends_an_alarm() {
    let mut watch = Watch::default();
    watch.from("nmea0183:x:II", 1, active(None), 1);
    watch
        .devices
        .lost(&["nmea0183:x:".to_owned()], &mut watch.alerts, secs(2));
    watch.from("nmea0183:x:SD", 1, DeviceSays::Over, 3);
    assert_eq!(watch.one().condition, Condition::Unknown);
}

#[test]
fn words_alone_do_not_make_an_unknown_alert_live() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    watch.devices.tick(&mut watch.alerts, secs(100));
    watch.says(DeviceSays::Text("Fire".to_owned()), 101);
    assert_eq!(watch.one().condition, Condition::Unknown);
}

#[test]
fn an_acknowledged_unknown_alert_makes_room_for_a_new_one() {
    let mut watch = Watch::default();
    for number in 0..32 {
        watch.from(SOUNDER, number, active(None), 1);
    }
    watch.devices.tick(&mut watch.alerts, secs(100));
    let id = watch.list()[0].id;
    watch.alerts.acknowledge(id, "crew", secs(100)).unwrap();
    assert_eq!(watch.from(SOUNDER, 99, active(None), 101), None);
    assert!(watch.list().iter().any(|a| a.details.values[0].1 == 99.0));
    assert_eq!(watch.list().len(), MAX_LIVE);
}

fn full_and_silent(watch: &mut Watch) {
    for number in 0..32 {
        watch.from(SOUNDER, number, active(None), 1);
    }
    watch.devices.tick(&mut watch.alerts, secs(100));
}

fn acknowledge_number(watch: &mut Watch, source: &str, number: u32) {
    let origin = Origin::Device {
        source: source.into(),
        id: number,
    };
    let id = watch
        .list()
        .into_iter()
        .find(|a| a.identity.origin == origin);
    let id = id.expect("listed").id;
    watch.alerts.acknowledge(id, "crew", secs(100)).unwrap();
}

#[test]
fn what_nobody_acknowledged_or_is_still_live_gives_no_room() {
    let refused = Some(Refused::Device(SOUNDER.to_owned()));
    let mut unseen = Watch::default();
    full_and_silent(&mut unseen);
    assert_eq!(unseen.from(SOUNDER, 99, active(None), 101), refused);
    // Acknowledged, but the device still says it.
    let mut live = Watch::default();
    for number in 0..32 {
        live.from(SOUNDER, number, active(None), 1);
    }
    acknowledge_number(&mut live, SOUNDER, 3);
    assert_eq!(live.from(SOUNDER, 99, active(None), 2), refused);
    // What another device raised makes no room here.
    let mut theirs = Watch::default();
    theirs.from("nmea0183:x:II", 1, active(None), 1);
    full_and_silent(&mut theirs);
    acknowledge_number(&mut theirs, "nmea0183:x:II", 1);
    assert_eq!(theirs.from(SOUNDER, 99, active(None), 101), refused);
}

#[test]
fn what_is_remembered_is_bounded_and_a_live_alert_is_never_forgotten() {
    let mut watch = Watch::default();
    watch.says(active(None), 1);
    let other = "nmea0183:x:II";
    let words = |n: u32| DeviceSays::Text(format!("alarm {n}"));
    // Fills what is remembered; number 0 is the oldest of the words.
    for n in 0..511 {
        watch.from(other, n, words(n), 2);
    }
    // Saying one again forgets none.
    watch.from("nmea0183:x:SD", 0, words(0), 3);
    watch.devices.tick(&mut watch.alerts, secs(100));
    assert_eq!(watch.one().condition, Condition::Unknown);
    watch.from(other, 510, words(510), 101);
    watch.from(other, 1, active(None), 101);
    let again = watch.list();
    let again = again.iter().find(|a| a.details.values[0].1 == 1.0);
    assert_eq!(again.unwrap().details.text.as_deref(), Some("alarm 1"));
}

#[test]
fn a_successor_ends_only_the_same_alert_of_the_same_connection() {
    let mut watch = Watch::default();
    let renamed = ["nmea2000:bus:12:".to_owned()];
    watch.from("nmea2000:bus:12", 7, active(None), 1);
    watch.from("nmea2000:bus:12", 8, active(None), 1);
    watch.from("nmea2000:bus:44", 9, active(None), 1);
    watch.devices.renamed(&renamed, &mut watch.alerts, secs(2));
    let condition = |watch: &Watch, source: &str, number: u32| {
        let origin = Origin::Device {
            source: source.into(),
            id: number,
        };
        let list = watch.list();
        list.iter()
            .find(|a| a.identity.origin == origin)
            .map(|a| a.condition)
    };
    // The device at 44 was not renamed: it is neither unknown nor anyone's to end.
    assert_eq!(
        condition(&watch, "nmea2000:bus:44", 9),
        Some(Condition::Active)
    );
    watch.from("nmea2000:other:abc", 7, active(None), 3);
    watch.from("nmea2000:bus:abc", 9, active(None), 3);
    for number in [7, 8] {
        assert_eq!(
            condition(&watch, "nmea2000:bus:12", number),
            Some(Condition::Unknown)
        );
    }
    assert_eq!(
        condition(&watch, "nmea2000:bus:44", 9),
        Some(Condition::Active)
    );
    watch.from("nmea2000:bus:abc", 7, active(None), 4);
    watch.from("nmea2000:bus:abc", 8, active(None), 4);
    for number in [7, 8] {
        assert_eq!(
            condition(&watch, "nmea2000:bus:12", number),
            Some(Condition::Ended)
        );
    }
}

// SPEC-0180, criterion 7: a list counts as hearing what it lists, and only that.
#[test]
fn a_list_keeps_only_what_it_lists_from_falling_silent() {
    let mut watch = Watch::default();
    watch.from(SOUNDER, 7, active(None), 0);
    watch.from(SOUNDER, 8, active(None), 0);
    watch.from(SOUNDER, 7, DeviceSays::Listed, 50);
    watch.devices.tick(&mut watch.alerts, secs(70));
    let conditions: Vec<_> = watch.list().iter().map(|a| a.condition).collect();
    assert_eq!(conditions, [Condition::Active, Condition::Unknown]);
    // Listed again, the silent one is heard again.
    watch.from(SOUNDER, 8, DeviceSays::Listed, 80);
    let conditions: Vec<_> = watch.list().iter().map(|a| a.condition).collect();
    assert_eq!(conditions, [Condition::Active, Condition::Active]);
}

#[test]
fn a_list_raises_nothing() {
    let mut watch = Watch::default();
    watch.says(DeviceSays::Listed, 0);
    assert!(watch.list().is_empty());
    watch.says(active(None), 1);
    watch.says(DeviceSays::Over, 2);
    watch.says(DeviceSays::Listed, 3);
    assert_eq!(watch.one().condition, Condition::Ended);
}
