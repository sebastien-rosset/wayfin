//! SPEC-0189, criteria 2, 3, 13: each format reads back through our own decoder.

use crate::n2k::typed::{AlertState, AlertThresholdStatus, AlertType, Typed, typed};
use crate::nmea0183::encode::MAX_OUTPUT_LEN;
use crate::nmea0183::parse::{self, AlertPriority, Sentence, parse};
use crate::output::{Origin, Outgoing, OutputGuard, OutputPolicy};

use super::{AlertFormat, AlertLevel, AlertReport};

fn report(text: &str) -> AlertReport<'_> {
    AlertReport {
        number: 7,
        level: AlertLevel::Alarm,
        over: false,
        acknowledged: false,
        silenced: false,
        revision: 1,
        text,
    }
}

fn written(format: AlertFormat, report: &AlertReport<'_>) -> Vec<Outgoing> {
    let guard = OutputGuard::new(OutputPolicy::default()).unwrap();
    guard.submit_alert(format, Origin::Engine, report).unwrap()
}

fn sentence(format: AlertFormat, report: &AlertReport<'_>) -> Sentence {
    let [Outgoing::Sentence(sentence)] = &written(format, report)[..] else {
        panic!("one sentence");
    };
    assert!(sentence.as_str().len() <= MAX_OUTPUT_LEN);
    assert!(sentence.as_str().starts_with("$EC"));
    parse(sentence.as_str()).unwrap()
}

fn messages(report: &AlertReport<'_>) -> (Typed, Typed) {
    let decoded: Vec<Typed> = written(AlertFormat::Alert, report)
        .iter()
        .map(|outgoing| {
            let Outgoing::Message(message) = outgoing else {
                panic!("a message");
            };
            typed(message.pgn(), message.data()).unwrap()
        })
        .collect();
    let [state, text] = <[Typed; 2]>::try_from(decoded).unwrap();
    (state, text)
}

#[test]
fn alr_reads_back() {
    let Sentence::Alr(alr) = sentence(AlertFormat::Alr, &report("Anchor drag")) else {
        panic!("ALR");
    };
    assert_eq!(alr.alarm, Some(7));
    assert_eq!(alr.threshold_exceeded, Some(true));
    assert_eq!(alr.acknowledged, Some(false));
    assert_eq!(alr.text.as_deref(), Some("Anchor drag"));
}

#[test]
fn alf_reads_back() {
    let Sentence::Alf(alf) = sentence(AlertFormat::Alf, &report("Anchor drag")) else {
        panic!("ALF");
    };
    assert_eq!(alf.alert.identifier, Some(7));
    assert_eq!(alf.priority, Some(AlertPriority::Alarm));
    assert_eq!(alf.state, Some(parse::AlertState::Unacknowledged));
    assert_eq!(alf.text.as_deref(), Some("Anchor drag"));
}

#[test]
fn messages_read_back() {
    for (level, expected) in [
        (AlertLevel::Emergency, AlertType::EmergencyAlarm),
        (AlertLevel::Alarm, AlertType::Alarm),
        (AlertLevel::Warning, AlertType::Warning),
    ] {
        let said = AlertReport {
            level,
            ..report("Anchor drag")
        };
        let (Typed::Alert(state), Typed::AlertText(text)) = messages(&said) else {
            panic!("126983 and 126985");
        };
        assert_eq!(state.id.alert_id, Some(7));
        assert_eq!(state.id.alert_type, Some(expected));
        assert_eq!(state.state, Some(AlertState::Active));
        assert_eq!(text.alert_id, Some(7));
        assert_eq!(text.description.as_deref(), Some("Anchor drag"));
    }
}

#[test]
fn acknowledged_silenced_and_over_are_said_where_the_format_can() {
    let acknowledged = AlertReport {
        acknowledged: true,
        ..report("x")
    };
    let silenced = AlertReport {
        silenced: true,
        ..report("x")
    };
    let over = AlertReport {
        over: true,
        ..report("x")
    };
    let alr = |r: &AlertReport<'_>| match sentence(AlertFormat::Alr, r) {
        Sentence::Alr(alr) => (alr.threshold_exceeded, alr.acknowledged),
        _ => panic!("ALR"),
    };
    assert_eq!(alr(&acknowledged), (Some(true), Some(true)));
    // ALR cannot say silenced: it stays active.
    assert_eq!(alr(&silenced), (Some(true), Some(false)));
    assert_eq!(alr(&over).0, Some(false));
    let alf = |r: &AlertReport<'_>| match sentence(AlertFormat::Alf, r) {
        Sentence::Alf(alf) => alf.state.unwrap(),
        _ => panic!("ALF"),
    };
    assert_eq!(alf(&acknowledged), parse::AlertState::Acknowledged);
    assert_eq!(alf(&silenced), parse::AlertState::Silenced);
    assert_eq!(alf(&over), parse::AlertState::Normal);
    let n2k = |r: &AlertReport<'_>| match messages(r).0 {
        Typed::Alert(state) => state.state.unwrap(),
        _ => panic!("126983"),
    };
    assert_eq!(n2k(&acknowledged), AlertState::Acknowledged);
    assert_eq!(n2k(&silenced), AlertState::Silenced);
    assert_eq!(n2k(&over), AlertState::Normal);
}

#[test]
fn a_long_or_unwritable_text_is_still_written() {
    let text = format!("Grib, $1*2\r\n\u{e9} {}", "long ".repeat(100));
    for format in [AlertFormat::Alr, AlertFormat::Alf] {
        let said = match sentence(format, &report(&text)) {
            Sentence::Alr(alr) => alr.text.unwrap(),
            Sentence::Alf(alf) => alf.text.unwrap(),
            _ => panic!("an alert"),
        };
        assert!(said.starts_with("Grib   1 2"), "{said}");
    }
    let (_, Typed::AlertText(said)) = messages(&report(&text)) else {
        panic!("126985");
    };
    assert!(said.description.unwrap().starts_with("Grib   1 2"));
}

#[test]
fn nothing_is_written_for_what_is_not_the_engines() {
    let guard = OutputGuard::new(OutputPolicy::default()).unwrap();
    for origin in [Origin::Ai, Origin::Plugin, Origin::Replay] {
        let said = guard.submit_alert(AlertFormat::Alr, origin, &report("x"));
        assert!(said.is_none());
    }
}

/// Criterion 1: the names that a connection document uses.
#[test]
fn each_format_has_its_name() {
    assert_eq!(AlertFormat::named("alr"), Some(AlertFormat::Alr));
    assert_eq!(AlertFormat::named("alf"), Some(AlertFormat::Alf));
    assert_eq!(AlertFormat::named("alert"), Some(AlertFormat::Alert));
    assert_eq!(AlertFormat::named("apb"), None);
}

/// Criterion 13: the message says whether the threshold is still crossed.
#[test]
fn the_threshold_status_says_whether_it_is_over() {
    for (over, expected) in [
        (false, AlertThresholdStatus::ThresholdExceeded),
        (true, AlertThresholdStatus::Normal),
    ] {
        let mut told = report("Anchor drag");
        told.over = over;
        let (Typed::Alert(state), _) = messages(&told) else {
            panic!("the state of an alert");
        };
        assert_eq!(state.threshold_status, Some(expected));
    }
}
