//! SPEC-0180: ALF, ALC and ALA become alerts of other devices.

use std::time::Duration;

use engine_api::{DeviceReport, DeviceSays, Priority};

use super::{origin, sentence};
use crate::receive::{Received, Rejection, Sentences};

const DEVICE: &str = "nmea0183:gps1:RA";

fn read(lines: &mut Sentences, seconds: u64, body: &str) -> Result<Received, Rejection> {
    lines.receive(Duration::from_secs(seconds), sentence(body).as_bytes())
}

fn report(body: &str) -> Result<DeviceReport, Rejection> {
    let mut lines = Sentences::new(origin());
    read(&mut lines, 0, body).map(|received| match received {
        Received::Alert(report) => *report,
        other => panic!("not an alert: {other:?}"),
    })
}

fn alf(priority: &str, state: &str) -> String {
    format!("RAALF,1,1,0,120000,B,{priority},{state},SAL,3012,2,1,0,Lost target")
}

fn active(priority: Priority, text: &str, acknowledged: bool) -> DeviceSays {
    DeviceSays::Active {
        priority,
        text: Some(text.to_owned()),
        acknowledged,
    }
}

// Criteria 1, 2 and 4.
#[test]
fn an_alf_is_an_alert_of_its_device() {
    let said = report(&alf("W", "V")).unwrap();
    assert_eq!(said.device, DEVICE);
    assert_eq!(said.about, "alf:SAL:2");
    assert_eq!(said.number, 3012);
    assert_eq!(said.says, active(Priority::Warning, "Lost target", false));
}

#[test]
fn each_priority_letter_and_none() {
    for (letter, priority) in [
        ("E", Priority::Emergency),
        ("A", Priority::Alarm),
        ("W", Priority::Warning),
        ("C", Priority::Caution),
        ("", Priority::Alarm),
    ] {
        let said = report(&alf(letter, "V")).unwrap();
        assert_eq!(
            said.says,
            active(priority, "Lost target", false),
            "{letter}"
        );
    }
}

// Criteria 2 and 3.
#[test]
fn each_state() {
    for (state, acknowledged) in [("V", false), ("S", false), ("A", true), ("O", true)] {
        let said = report(&alf("A", state)).unwrap();
        assert_eq!(
            said.says,
            active(Priority::Alarm, "Lost target", acknowledged),
            "{state}"
        );
    }
    for state in ["U", "N"] {
        assert_eq!(report(&alf("A", state)).unwrap().says, DeviceSays::Over);
    }
}

#[test]
fn no_identifier_or_no_state_says_nothing() {
    for body in [
        "RAALF,1,1,0,,B,A,V,SAL,,2,1,0,x",
        "RAALF,1,1,0,,B,A,,SAL,3012,2,1,0,x",
    ] {
        assert_eq!(report(body), Err(Rejection::NoValues), "{body}");
    }
}

// Criterion 5.
#[test]
fn a_second_sentence_completes_the_text() {
    let mut lines = Sentences::new(origin());
    let first = read(&mut lines, 0, "RAALF,2,1,4,,B,A,V,SAL,3012,2,1,0,Lost ");
    let Ok(Received::Alert(first)) = first else {
        panic!("{first:?}");
    };
    assert_eq!(first.says, active(Priority::Alarm, "Lost ", false));
    let second = read(&mut lines, 1, "RAALF,2,2,4,,,,,,3012,,,,target 7");
    let Ok(Received::Alert(second)) = second else {
        panic!("{second:?}");
    };
    assert_eq!((second.about, second.number), (first.about, first.number));
    assert_eq!(second.says, DeviceSays::Text("Lost target 7".to_owned()));
}

#[test]
fn a_second_sentence_alone_or_late_raises_nothing() {
    let second = "RAALF,2,2,4,,,,,,3012,,,,target 7";
    assert_eq!(report(second), Err(Rejection::NoValues));
    let mut lines = Sentences::new(origin());
    read(&mut lines, 0, "RAALF,2,1,4,,B,A,V,SAL,3012,2,1,0,Lost ").unwrap();
    assert_eq!(read(&mut lines, 4, second), Err(Rejection::NoValues));
}

// Criterion 6.
#[test]
fn manufacturer_and_instance_tell_alerts_apart() {
    let about = |body: &str| report(body).unwrap().about;
    let one = about("RAALF,1,1,0,,B,A,V,SAL,3012,1,1,0,x");
    assert_ne!(one, about("RAALF,1,1,0,,B,A,V,SAL,3012,2,1,0,x"));
    assert_ne!(one, about("RAALF,1,1,0,,B,A,V,FUR,3012,1,1,0,x"));
}

// Criterion 7.
#[test]
fn an_alc_lists_the_alerts_it_speaks_of() {
    let mut lines = Sentences::new(origin());
    let listed = read(&mut lines, 0, "RAALC,1,1,0,2,SAL,3012,2,1,,3008,,1");
    let Ok(Received::AlertList(reports)) = listed else {
        panic!("{listed:?}");
    };
    let named: Vec<_> = reports
        .iter()
        .map(|r| (r.device.as_str(), r.about.as_str(), r.number, &r.says))
        .collect();
    assert_eq!(
        named,
        [
            (DEVICE, "alf:SAL:2", 3012, &DeviceSays::Listed),
            (DEVICE, "alf::", 3008, &DeviceSays::Listed),
        ]
    );
    assert_eq!(
        read(&mut lines, 1, "RAALC,1,1,0,0"),
        Err(Rejection::NoValues)
    );
}

// Criterion 8.
#[test]
fn an_ala_is_an_alarm_until_it_is_normal() {
    let ala = |condition: &str, state: &str| {
        format!("FRALA,143955,FR,OT,00,901,{condition},{state},Syst Fault")
    };
    let said = report(&ala("H", "V")).unwrap();
    assert_eq!(said.device, "nmea0183:gps1:FR");
    assert_eq!(said.about, "ala:FR:OT:0");
    assert_eq!(said.number, 901);
    assert_eq!(said.says, active(Priority::Alarm, "Syst Fault", false));
    assert_eq!(
        report(&ala("H", "A")).unwrap().says,
        active(Priority::Alarm, "Syst Fault", true)
    );
    assert_eq!(report(&ala("N", "V")).unwrap().says, DeviceSays::Over);
    assert_eq!(report(&ala("", "V")), Err(Rejection::NoValues));
}

// Criterion 9.
#[test]
fn arc_and_acn_change_nothing() {
    for body in ["RAARC,120000,SAL,3012,2,A", "RAACN,120000,SAL,3012,2,A,C"] {
        assert_eq!(report(body), Err(Rejection::NoValues), "{body}");
    }
}

/// The first or second sentence of a warning of two with message identifier 4.
fn half(part: u8, text: &str) -> String {
    if part == 1 {
        format!("RAALF,2,1,4,120000,B,W,V,SAL,3012,2,1,0,{text}")
    } else {
        format!("RAALF,2,2,4,,,,,SAL,3012,2,1,0,{text}")
    }
}

// Criterion 11: a first half sent again replaces the one that waits.
#[test]
fn the_second_sentence_joins_the_latest_first_one() {
    let mut lines = Sentences::new(origin());
    read(&mut lines, 0, &half(1, "Lost ")).unwrap();
    read(&mut lines, 1, &half(1, "Engine ")).unwrap();
    let joined = match read(&mut lines, 1, &half(2, "room")).unwrap() {
        Received::Alert(report) => report.says,
        other => panic!("not an alert: {other:?}"),
    };
    assert_eq!(joined, DeviceSays::Text("Engine room".to_owned()));
}

// Criterion 11: at most eight first halves wait; the oldest is given up.
#[test]
fn the_waiting_list_is_bounded() {
    let first = |n: u32| format!("RAALF,2,1,{n},120000,B,W,V,SAL,30{n:02},2,1,0,a");
    let second = |n: u32| format!("RAALF,2,2,{n},,,,,SAL,30{n:02},2,1,0,b");
    let mut lines = Sentences::new(origin());
    for n in 0..9 {
        read(&mut lines, 0, &first(n)).unwrap();
    }
    assert_eq!(read(&mut lines, 1, &second(0)), Err(Rejection::NoValues));
    for n in 1..9 {
        assert!(read(&mut lines, 1, &second(n)).is_ok(), "{n}");
    }
}

// Criterion 11: a second sentence joins only the first of its own device, message and alert.
#[test]
fn a_second_sentence_of_another_message_alert_or_device_joins_nothing() {
    let mut lines = Sentences::new(origin());
    read(&mut lines, 0, &half(1, "Engine ")).unwrap();
    for other in [
        "RAALF,2,2,5,,,,,SAL,3012,2,1,0,room",
        "RAALF,2,2,4,,,,,SAL,3013,2,1,0,room",
        "IIALF,2,2,4,,,,,SAL,3012,2,1,0,room",
    ] {
        assert_eq!(
            read(&mut lines, 1, other),
            Err(Rejection::NoValues),
            "{other}"
        );
    }
    assert!(read(&mut lines, 1, &half(2, "room")).is_ok());
}
