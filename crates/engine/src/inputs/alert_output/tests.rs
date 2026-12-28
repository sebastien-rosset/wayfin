//! Tests for SPEC-0189, criteria 1 and 4 to 11, through the pipeline on a manual clock.

use std::time::Duration;

use engine_api::{Details, Identity, Monotonic, Origin, Priority, Subject};
use ingest::n2k::stream::GatewayFormat;
use ingest::output::{AlertFormat, Outgoing};
use navcore::alerts::Raise;
use transport::{ConnectionId, Event};

use crate::inputs::Pipeline;
use crate::inputs::course_output::OUTPUT_STOPPED;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn pipeline() -> Pipeline {
    Pipeline::new(&["helm".to_owned(), "other".to_owned()])
}

fn writing(formats: &[AlertFormat]) -> Pipeline {
    let mut p = pipeline();
    p.set_alert_output(&[(0, formats.to_vec())], false).unwrap();
    p
}

fn identity(kind: &'static str) -> Identity {
    Identity {
        kind: kind.into(),
        subject: Subject::OwnVessel,
        origin: Origin::Engine("test".into()),
    }
}

fn raise(p: &mut Pipeline, millis: u64, kind: &'static str, priority: Priority) {
    let raise = Raise {
        identity: identity(kind),
        priority,
        details: Details::default(),
    };
    p.raise(raise, ms(millis));
}

fn tick(p: &mut Pipeline, millis: u64) -> Vec<String> {
    p.tick(ms(millis));
    p.take_output()
        .into_iter()
        .map(|ready| match ready.outgoing {
            Outgoing::Sentence(sentence) => sentence.as_str().to_owned(),
            Outgoing::Message(message) => message.pgn().to_string(),
            Outgoing::Frames(frames) => panic!("frames: {frames:?}"),
        })
        .collect()
}

/// What is written in each second from `from` to `to`, with the second.
fn seconds(p: &mut Pipeline, from: u64, to: u64) -> Vec<(u64, String)> {
    (from..=to)
        .flat_map(|second| {
            tick(p, second * 1000)
                .into_iter()
                .map(move |text| (second, text))
        })
        .collect()
}

/// The fields of an ALR: number, condition, acknowledge.
fn alr(sentence: &str) -> (&str, &str, &str) {
    let fields: Vec<&str> = sentence.split(',').collect();
    (fields[2], fields[3], fields[4])
}

fn cautions(p: &Pipeline) -> usize {
    p.alerts()
        .load()
        .iter()
        .filter(|alert| alert.identity.kind == OUTPUT_STOPPED)
        .count()
}

/// Criterion 1.
#[test]
fn nothing_is_written_unless_asked() {
    let mut p = pipeline();
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    assert!(seconds(&mut p, 1, 30).is_empty());
}

/// Criteria 4 and 5.
#[test]
fn repeated_while_it_lives_and_ended_twice() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    let said = seconds(&mut p, 1, 60);
    assert_eq!(said[0].0, 1);
    assert!(said.windows(2).all(|two| two[1].0 - two[0].0 <= 10));
    assert!(said.last().unwrap().0 > 50);
    p.alerts.end(&identity("anchor.drag"), ms(61_000));
    let ends = seconds(&mut p, 61, 120);
    let at: Vec<u64> = ends.iter().map(|(second, _)| *second).collect();
    assert_eq!(at, [61, 71]);
    assert!(ends.iter().all(|(_, text)| alr(text).1 == "V"));
}

/// Criterion 3.
#[test]
fn an_acknowledgement_is_said_at_once() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    let first = tick(&mut p, 1000);
    assert_eq!(alr(&first[0]).2, "V");
    let id = p.alerts().load()[0].id;
    p.acknowledge(id, "helm", ms(1500)).unwrap();
    let after = tick(&mut p, 2000);
    assert_eq!(alr(&after[0]).1, "A");
    assert_eq!(alr(&after[0]).2, "A");
}

/// Criterion 6.
#[test]
fn unknown_is_still_active() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    tick(&mut p, 1000);
    p.alerts.unknown(&identity("anchor.drag"), ms(1500));
    let said = seconds(&mut p, 2, 15);
    assert!(!said.is_empty());
    assert!(said.iter().all(|(_, text)| alr(text).1 == "A"));
}

/// Criterion 7.
#[test]
fn neither_a_caution_nor_a_devices_alert_is_written() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "source.changed", Priority::Caution);
    // A sounder's own alarm.
    let body = "SDALR,,051,A,V,Shallow";
    p.handle(&Event::Line {
        connection: 1,
        at: Duration::from_millis(200),
        sender: None,
        bytes: format!("${body}*{:02X}", ingest::nmea0183::checksum(body)).into_bytes(),
    });
    assert!(seconds(&mut p, 1, 15).is_empty());
    assert!(!p.alerts().load().is_empty());
}

/// Criterion 8.
#[test]
fn each_alert_keeps_its_own_number() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    let first = tick(&mut p, 1000);
    raise(&mut p, 1100, "mob", Priority::Emergency);
    let second = tick(&mut p, 2000);
    assert_ne!(alr(&first[0]).0, alr(&second[0]).0);
    let later = seconds(&mut p, 3, 20);
    for (_, text) in &later {
        assert!([alr(&first[0]).0, alr(&second[0]).0].contains(&alr(text).0));
    }
    assert!(later.iter().any(|(_, t)| alr(t).0 == alr(&first[0]).0));
    assert!(later.iter().any(|(_, t)| alr(t).0 == alr(&second[0]).0));
}

/// Criterion 9.
#[test]
fn what_comes_back_raises_nothing() {
    for format in [AlertFormat::Alr, AlertFormat::Alf] {
        let mut p = writing(&[format]);
        raise(&mut p, 100, "anchor.drag", Priority::Alarm);
        let said = tick(&mut p, 1000);
        p.handle(&Event::Line {
            connection: 0,
            at: Duration::from_millis(1100),
            sender: None,
            bytes: said[0].clone().into_bytes(),
        });
        let again = seconds(&mut p, 2, 8);
        assert!(again.is_empty(), "{format:?}: {again:?}");
        assert_eq!(p.alerts().load().len(), 1, "{format:?}");
    }
}

/// Criterion 10.
#[test]
fn a_failed_write_is_told_once_and_ends() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    tick(&mut p, 1000);
    p.alert_output_unsent(ms(1000));
    tick(&mut p, 2000);
    p.alert_output_unsent(ms(2000));
    tick(&mut p, 3000);
    assert_eq!(cautions(&p), 1);
    let active = |p: &Pipeline| {
        p.alerts().load().iter().any(|alert| {
            alert.identity.kind == OUTPUT_STOPPED
                && alert.condition == engine_api::Condition::Active
        })
    };
    assert!(active(&p));
    seconds(&mut p, 4, 20);
    assert!(!active(&p));
}

/// Criterion 11.
#[test]
fn nothing_is_written_from_a_replayed_log() {
    let mut p = writing(&[AlertFormat::Alr]);
    p.set_replaying(true);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    assert!(seconds(&mut p, 1, 30).is_empty());
}

/// The body of the frame an Actisense gateway gives for a message that it received.
fn received(pgn: u32, data: &[u8]) -> Vec<u8> {
    let mut body = vec![2];
    body.extend(&pgn.to_le_bytes()[..3]);
    // To all, from address 5, at time 0.
    body.extend([255, 5, 0, 0, 0, 0, data.len() as u8]);
    body.extend(data);
    let mut all = vec![0x93, body.len() as u8];
    all.extend(&body);
    let sum = all.iter().fold(0_u8, |sum, &byte| sum.wrapping_add(byte));
    all.push(sum.wrapping_neg());
    all
}

/// Criterion 9, for the messages of a gateway.
#[test]
fn messages_that_come_back_raise_nothing() {
    let gateway = Some(GatewayFormat::ActisenseBinary);
    let mut p = Pipeline::with_formats(&["bus".to_owned()], &[gateway]);
    p.set_alert_output(&[(0, vec![AlertFormat::Alert])], false)
        .unwrap();
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    p.tick(ms(1000));
    for ready in p.take_output() {
        let Outgoing::Message(message) = ready.outgoing else {
            panic!("a message");
        };
        p.handle(&Event::Line {
            connection: 0,
            at: Duration::from_millis(1100),
            sender: None,
            bytes: received(message.pgn(), message.data()),
        });
    }
    assert!(seconds(&mut p, 2, 8).is_empty());
    assert_eq!(p.alerts().load().len(), 1);
}

/// Criterion 9: it may come back on another connection than it went out on.
#[test]
fn what_comes_back_elsewhere_raises_nothing() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    let said = tick(&mut p, 1000);
    heard(&mut p, 1, &said[0]);
    seconds(&mut p, 2, 4);
    assert_eq!(p.alerts().load().len(), 1);
}

/// Another device's alarm with the number of one of ours is not taken for an echo.
#[test]
fn another_devices_alarm_of_the_same_number_is_heard() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    tick(&mut p, 1000);
    for body in [
        "ECALR,,001,A,V,High water in the bilge",
        "SDALR,,001,A,V,Anchor drag",
    ] {
        let sum = ingest::nmea0183::checksum(body);
        heard(&mut p, 1, &format!("${body}*{sum:02X}"));
    }
    seconds(&mut p, 2, 4);
    assert_eq!(p.alerts().load().len(), 3);
}

/// A sentence that arrives on `connection`.
fn heard(p: &mut Pipeline, connection: ConnectionId, text: &str) {
    p.handle(&Event::Line {
        connection,
        at: Duration::from_millis(1100),
        sender: None,
        bytes: text.as_bytes().to_vec(),
    });
}

/// Criterion 3: each change of what is said is a new revision of the same alert.
#[test]
fn a_change_raises_the_revision() {
    let mut p = writing(&[AlertFormat::Alf]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    // $ECALF,1,1,0,,B,priority,state,,number,instance,revision,escalation,text
    let revision = |said: &[String]| said[0].split(',').nth(11).map(str::to_owned);
    let first = tick(&mut p, 1000);
    assert_eq!(revision(&first).as_deref(), Some("1"));
    let id = p.alerts().load()[0].id;
    p.acknowledge(id, "helm", ms(1500)).unwrap();
    assert_eq!(revision(&tick(&mut p, 2000)).as_deref(), Some("2"));
}

/// Criterion 7: an alert that is now a caution has ended for the instruments.
#[test]
fn one_that_becomes_a_caution_is_ended() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    tick(&mut p, 1000);
    raise(&mut p, 1500, "anchor.drag", Priority::Caution);
    let said = seconds(&mut p, 2, 40);
    let at: Vec<u64> = said.iter().map(|(second, _)| *second).collect();
    assert_eq!(at, [2, 12]);
    assert!(said.iter().all(|(_, text)| alr(text).1 == "V"));
}

/// Criterion 10: the caution ends once writing has been well for 11 s.
#[test]
fn the_caution_ends_after_eleven_seconds_of_quiet() {
    let mut p = writing(&[AlertFormat::Alr]);
    p.alert_output_unsent(ms(1000));
    let active = |p: &Pipeline| {
        p.alerts().load().iter().any(|alert| {
            alert.identity.kind == OUTPUT_STOPPED
                && alert.condition == engine_api::Condition::Active
        })
    };
    tick(&mut p, 1000);
    assert!(active(&p));
    tick(&mut p, 11_999);
    assert!(active(&p));
    tick(&mut p, 12_000);
    assert!(!active(&p));
}

/// A connection that is gone is written to no more, and what waited for it is dropped.
#[test]
fn a_connection_that_is_removed_is_forgotten() {
    let mut p = pipeline();
    let formats = vec![AlertFormat::Alr];
    p.set_alert_output(&[(0, formats.clone()), (1, formats)], false)
        .unwrap();
    assert_eq!(p.alerted(), [0, 1].into());
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    p.tick(ms(1000));
    p.remove(1);
    let to: Vec<ConnectionId> = p.take_output().iter().map(|r| r.connection).collect();
    assert_eq!(to, [0]);
    assert_eq!(p.alerted(), [0].into());
    // It was wanted, so its going is told.
    tick(&mut p, 2000);
    assert_eq!(cautions(&p), 1);
}

/// One that nothing was written to goes without a word.
#[test]
fn another_connection_that_is_removed_is_not_told() {
    let mut p = writing(&[AlertFormat::Alr]);
    p.remove(1);
    tick(&mut p, 1000);
    assert_eq!(cautions(&p), 0);
    assert_eq!(p.alerted(), [0].into());
}

/// Criterion 9: what only looks like one of ours is another device's.
#[test]
fn an_alarm_of_another_number_is_heard() {
    let mut p = writing(&[AlertFormat::Alr]);
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    tick(&mut p, 1000);
    let body = "ECALR,,002,A,V,Anchor drag";
    let sum = ingest::nmea0183::checksum(body);
    heard(&mut p, 1, &format!("${body}*{sum:02X}"));
    seconds(&mut p, 2, 4);
    assert_eq!(p.alerts().load().len(), 2);
}

/// Criterion 9: no sentence is an echo where none is written.
#[test]
fn a_sentence_is_heard_where_only_messages_are_written() {
    let gateway = Some(GatewayFormat::ActisenseBinary);
    let mut p = Pipeline::with_formats(&["bus".to_owned(), "other".to_owned()], &[gateway, None]);
    p.set_alert_output(&[(0, vec![AlertFormat::Alert])], false)
        .unwrap();
    raise(&mut p, 100, "anchor.drag", Priority::Alarm);
    p.tick(ms(1000));
    let body = "ECALR,,001,A,V,Anchor drag";
    let sum = ingest::nmea0183::checksum(body);
    heard(&mut p, 1, &format!("${body}*{sum:02X}"));
    p.tick(ms(2000));
    assert_eq!(p.alerts().load().len(), 2);
}
