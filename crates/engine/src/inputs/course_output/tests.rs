//! Tests for SPEC-0145, through the pipeline on a manual clock.

use std::time::Duration;

use engine_api::{CoursePoint, Monotonic};
use geodesy::Position;
use ingest::nmea0183::checksum;
use transport::Event;

use super::*;
use crate::inputs::Pipeline;

const ALL: [CourseSentence; 6] = [
    CourseSentence::Apb,
    CourseSentence::Rmb,
    CourseSentence::Xte,
    CourseSentence::Bod,
    CourseSentence::Bearing,
    CourseSentence::Waypoint,
];

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn line(p: &mut Pipeline, millis: u64, body: &str) {
    p.handle(&Event::Line {
        connection: 0,
        at: Duration::from_millis(millis),
        sender: None,
        bytes: format!("${body}*{:02X}", checksum(body)).into_bytes(),
    });
}

/// A position at 48 07.038 N 11 31.000 E, at `millis`.
fn fix(p: &mut Pipeline, millis: u64) {
    line(p, millis, "GPGLL,4807.038,N,01131.000,E,123519,A");
}

fn boat() -> Pipeline {
    let mut p = Pipeline::new(&["pilot".to_owned(), "other".to_owned()]);
    fix(&mut p, 0);
    p.tick(ms(0));
    p
}

fn go_to(p: &mut Pipeline, name: &str, at: u64) {
    let to = CoursePoint {
        position: Position::from_degrees(48.2, 11.6).unwrap(),
        name: name.to_owned(),
    };
    p.navigate(ms(at), |navigator, from, alerts, now| {
        navigator.go_to(to, from, alerts, now)
    })
    .unwrap();
}

/// A boat going to a point, with every sentence chosen.
fn steering() -> Pipeline {
    let mut p = boat();
    p.set_course_output(Some((0, ALL.to_vec()))).unwrap();
    go_to(&mut p, "MARK", 0);
    p
}

/// Ticks with a fresh position and gives the sentences.
fn at(p: &mut Pipeline, millis: u64) -> Vec<String> {
    fix(p, millis);
    tick(p, millis)
}

fn tick(p: &mut Pipeline, millis: u64) -> Vec<String> {
    p.tick(ms(millis));
    p.take_output()
        .into_iter()
        .map(|ready| {
            assert_eq!(ready.connection, 0);
            ready.sentence.as_str().to_owned()
        })
        .collect()
}

fn formatters(sentences: &[String]) -> Vec<&str> {
    sentences.iter().filter_map(|s| s.get(3..6)).collect()
}

fn cautions(p: &Pipeline) -> usize {
    p.alerts()
        .load()
        .iter()
        .filter(|alert| {
            alert.identity.kind == OUTPUT_STOPPED
                && alert.condition == engine_api::Condition::Active
        })
        .count()
}

#[test]
fn nothing_is_said_unless_a_connection_is_chosen() {
    let mut p = boat();
    go_to(&mut p, "MARK", 0);
    for millis in [100, 3000, 9000] {
        assert!(at(&mut p, millis).is_empty());
    }
    assert_eq!(cautions(&p), 0);
}

#[test]
fn the_chosen_sentences_say_the_course_once_a_second() {
    let mut p = steering();
    let said = at(&mut p, 100);
    assert_eq!(
        formatters(&said),
        ["APB", "RMB", "XTE", "BWR", "BOD", "WPL"]
    );
    assert!(said.iter().all(|s| s.starts_with("$EC")), "{said:?}");
    assert!(
        said[1].contains("MARK,4812.0000,N,01136.0000,E"),
        "{said:?}"
    );
    assert!(at(&mut p, 500).is_empty());
    assert_eq!(
        formatters(&at(&mut p, 1100)),
        ["APB", "RMB", "XTE", "BWR", "BOD"]
    );
    assert_eq!(cautions(&p), 0);
}

#[test]
fn only_what_is_chosen_is_said_and_the_other_bearing_raises_nothing() {
    let mut p = boat();
    p.set_course_output(Some((0, vec![CourseSentence::Bearing])))
        .unwrap();
    go_to(&mut p, "MARK", 0);
    for second in 1..12 {
        assert_eq!(formatters(&at(&mut p, second * 1000)), ["BWR"]);
    }
    assert_eq!(cautions(&p), 0);
}

#[test]
fn a_course_that_is_stopped_says_nothing_and_raises_nothing() {
    let mut p = steering();
    at(&mut p, 100);
    p.navigate(ms(200), |navigator, _, alerts, now| {
        navigator.stop(alerts, now);
    });
    for millis in [1200, 9000, 20_000] {
        assert!(at(&mut p, millis).is_empty());
    }
    assert_eq!(cautions(&p), 0);
}

#[test]
fn a_restored_course_is_not_sent_until_it_is_touched() {
    let mut before = steering();
    let saved = before.navigate(ms(0), |navigator, _, _, _| navigator.saved());
    let mut p = boat();
    p.set_course_output(Some((0, ALL.to_vec()))).unwrap();
    p.navigate(ms(0), |navigator, _, _, _| navigator.restore(saved));
    for millis in [100, 3000, 9000] {
        assert!(at(&mut p, millis).is_empty());
    }
    assert_eq!(cautions(&p), 0);
    go_to(&mut p, "MARK", 9000);
    assert!(!at(&mut p, 9100).is_empty());
}

#[test]
fn an_old_position_stops_the_output_with_one_caution_until_it_is_back() {
    let mut p = steering();
    at(&mut p, 100);
    assert!(tick(&mut p, 2500).is_empty());
    assert_eq!(cautions(&p), 1);
    assert!(tick(&mut p, 20_000).is_empty());
    assert_eq!(cautions(&p), 1);
    assert!(!at(&mut p, 21_000).is_empty());
    assert_eq!(cautions(&p), 0);
}

#[test]
fn a_log_that_is_being_read_stops_the_output() {
    let mut p = steering();
    p.set_replaying(true);
    assert!(at(&mut p, 100).is_empty());
    assert_eq!(cautions(&p), 1);
}

#[test]
fn a_failed_send_is_cautioned_until_five_seconds_pass_without_one() {
    let mut p = steering();
    assert!(!at(&mut p, 100).is_empty());
    p.output_unsent(ms(100));
    at(&mut p, 200);
    assert_eq!(cautions(&p), 1);
    at(&mut p, 4000);
    assert_eq!(cautions(&p), 1);
    at(&mut p, 5200);
    assert_eq!(cautions(&p), 0);
}

#[test]
fn a_gateway_or_a_connection_that_is_not_there_cannot_be_chosen() {
    let mut p = Pipeline::with_formats(
        &["bus".to_owned()],
        &[Some(ingest::n2k::stream::GatewayFormat::ActisenseAscii)],
    );
    for connection in [0, 7] {
        assert!(
            p.set_course_output(Some((connection, ALL.to_vec())))
                .is_err()
        );
    }
}

#[test]
fn a_course_from_the_chosen_connection_is_not_taken() {
    let mut p = steering();
    line(
        &mut p,
        100,
        "GPRMB,A,0.66,L,FAR,AWAY,4917.24,N,12309.57,W,001.3,052.5,000.5,V",
    );
    p.tick(ms(200));
    let course = p.cell().load().received_course(ms(200));
    assert!(course.is_none(), "{course:?}");
}

#[test]
fn a_name_a_sentence_cannot_hold_is_cleaned_and_cut() {
    let mut p = steering();
    go_to(&mut p, "Fuel, *dock$ north", 0);
    let said = at(&mut p, 100);
    assert!(said[1].contains(",Fuel d,"), "{said:?}");
    assert_eq!(said.len(), 6);
}
