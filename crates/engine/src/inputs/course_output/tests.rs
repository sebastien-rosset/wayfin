//! Tests for SPEC-0145, through the pipeline on a manual clock.

use std::time::Duration;

use engine_api::{
    ActiveCourse, CoursePoint, LegMargins, LegMethod, LegSet, LegValues, Monotonic, SteerTo,
};
use geodesy::{Angle, Position};
use ingest::nmea0183::checksum;
use ingest::nmea0183::parse::{
    Apb, BearingReference, Bwr, Rmb, Sentence as Said, Steer, Validity, Xte, parse,
};
use navcore::alerts::Alerts;
use transport::Event;

use super::*;
use crate::inputs::Pipeline;

mod gateway;
mod magnetic;

const ALL: [CourseSentence; 6] = [
    CourseSentence::Apb,
    CourseSentence::Rmb,
    CourseSentence::Xte,
    CourseSentence::Bod,
    CourseSentence::Bearing,
    CourseSentence::Waypoint,
];

fn text(outgoing: &ingest::output::Outgoing) -> String {
    match outgoing {
        ingest::output::Outgoing::Sentence(sentence) => sentence.as_str().to_owned(),
        other => panic!("not a sentence: {other:?}"),
    }
}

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
    p.set_course_bearings(CourseBearings::True);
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
            text(&ready.outgoing)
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
        ["APB", "RMB", "XTE", "BOD", "BWR", "WPL"]
    );
    assert!(said.iter().all(|s| s.starts_with("$EC")), "{said:?}");
    assert!(
        said[1].contains("MARK,4812.0000,N,01136.0000,E"),
        "{said:?}"
    );
    assert!(at(&mut p, 500).is_empty());
    assert_eq!(
        formatters(&at(&mut p, 1100)),
        ["APB", "RMB", "XTE", "BOD", "BWR"]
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
    // It stays until the output has been well for a while, so that a poor source does not flap it.
    assert_eq!(cautions(&p), 1);
    for second in 22..=33 {
        at(&mut p, second * 1000);
    }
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
fn a_failed_send_is_cautioned_until_eleven_seconds_pass_without_one() {
    let mut p = steering();
    assert!(!at(&mut p, 100).is_empty());
    p.output_unsent(ms(100));
    at(&mut p, 200);
    assert_eq!(cautions(&p), 1);
    for second in 1..=10 {
        at(&mut p, second * 1000);
    }
    assert_eq!(cautions(&p), 1);
    at(&mut p, 11_200);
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

// --- what is said, value by value -----------------------------------------------------------------

fn course(method: LegMethod, steer: SteerTo, name: &str) -> ActiveCourse {
    ActiveCourse {
        destination: CoursePoint {
            position: Position::from_degrees(48.2, 11.6).unwrap(),
            name: name.to_owned(),
        },
        leg_start: Position::from_degrees(48.0, 11.4).unwrap(),
        method,
        margins: None,
        route: None,
        arrived: false,
        restored: false,
        values: Some(LegValues {
            distance: 1852.0,
            bearing: Angle::from_degrees(45.0),
            track: Angle::from_degrees(50.0),
            cross_track: 185.2,
            steer: Some(steer),
            closing_speed: Some(2.0),
            time_to_go: None,
            magnetic: None,
        }),
    }
}

/// An output of its own, stepped with this course and a position this old.
struct Alone {
    output: CourseOutput,
    alerts: Alerts,
}

impl Alone {
    fn new(chosen: &[CourseSentence]) -> Self {
        let mut output = CourseOutput::default();
        output.set_bearings(CourseBearings::True);
        output.choose(Some((0, chosen.to_vec())));
        Self {
            output,
            alerts: Alerts::default(),
        }
    }

    fn step(&mut self, course: &ActiveCourse, age: Option<u64>, millis: u64) -> Vec<Said> {
        let age = age.map(Duration::from_millis);
        self.output
            .step(Some(course), age, false, &mut self.alerts, ms(millis));
        self.output
            .take()
            .into_iter()
            .map(|ready| parse(&text(&ready.outgoing)).expect("our own sentence"))
            .collect()
    }

    fn cautioned(&self) -> bool {
        self.alerts
            .cell()
            .load()
            .iter()
            .any(|alert| alert.condition == engine_api::Condition::Active)
    }
}

fn near(got: Option<f64>, want: f64) -> bool {
    got.is_some_and(|got| (got - want).abs() < 1.0)
}

fn degrees(got: Option<Angle>, want: f64) -> bool {
    got.is_some_and(|got| (got.degrees() - want).abs() < 0.1)
}

#[test]
fn every_sentence_says_the_values_and_the_side_of_the_course() {
    for (side, letter) in [
        (SteerTo::Port, Steer::Left),
        (SteerTo::Starboard, Steer::Right),
    ] {
        let mut alone = Alone::new(&ALL);
        let said = alone.step(&course(LegMethod::Rhumb, side, "MARK"), Some(0), 0);
        assert_eq!(said.len(), 6);
        for sentence in said {
            match sentence {
                Said::Apb(Apb {
                    status: Validity::Valid(d),
                    ..
                }) => {
                    let off = d.cross_track.unwrap();
                    assert!(near(Some(off.distance), 185.2));
                    assert_eq!(off.steer, Some(letter));
                    assert_eq!(d.arrival_circle_entered, Some(false));
                    let track = d.bearing_origin_to_destination.unwrap();
                    assert!(degrees(Some(track.angle), 50.0));
                    assert_eq!(track.reference, BearingReference::True);
                    assert!(degrees(d.bearing_to_destination.map(|b| b.angle), 45.0));
                    assert!(degrees(d.heading_to_steer.map(|b| b.angle), 45.0));
                }
                Said::Rmb(Rmb {
                    status: Validity::Valid(d),
                    ..
                }) => {
                    assert_eq!(d.cross_track.unwrap().steer, Some(letter));
                    assert!(near(d.range, 1852.0));
                    assert!(degrees(d.bearing, 45.0));
                    assert!(d.closing_velocity.is_some_and(|v| (v - 2.0).abs() < 0.1));
                    assert_eq!(d.arrival, Some(false));
                }
                Said::Xte(Xte {
                    status: Validity::Valid(d),
                    ..
                }) => assert_eq!(d.cross_track.unwrap().steer, Some(letter)),
                Said::Bod(d) => assert!(degrees(d.bearing_true, 50.0)),
                Said::Bwr(Bwr {
                    status: Validity::Valid(d),
                    ..
                }) => {
                    assert!(degrees(d.bearing_true, 45.0));
                    assert!(near(d.distance, 1852.0));
                }
                Said::Wpl(d) => assert_eq!(d.name.unwrap().as_str(), "MARK"),
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn a_great_circle_leg_is_said_with_bwc_and_an_arrival_as_arrived() {
    let mut alone = Alone::new(&[CourseSentence::Bearing, CourseSentence::Rmb]);
    let mut arrived = course(LegMethod::GreatCircle, SteerTo::Port, "MARK");
    arrived.arrived = true;
    let said = alone.step(&arrived, Some(0), 0);
    assert!(matches!(said.first(), Some(Said::Bwc(_))), "{said:?}");
    assert!(
        matches!(
            said.get(1),
            Some(Said::Rmb(Rmb { status: Validity::Valid(d), .. })) if d.arrival == Some(true)
        ),
        "{said:?}"
    );
}

#[test]
fn the_waypoint_is_said_once_in_ten_seconds() {
    let mut alone = Alone::new(&[CourseSentence::Waypoint]);
    let course = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    let times: Vec<u64> = (0..=20)
        .filter(|second| !alone.step(&course, Some(0), second * 1000).is_empty())
        .collect();
    assert_eq!(times, [0, 10, 20]);
}

#[test]
fn a_position_that_is_gone_stops_the_output() {
    let mut alone = Alone::new(&ALL);
    let mut without = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    without.values = None;
    assert!(alone.step(&without, None, 0).is_empty());
    assert!(alone.cautioned());
}

#[test]
fn a_waypoint_that_loses_its_name_does_not_hold_the_caution() {
    let mut alone = Alone::new(&ALL);
    let named = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    assert!(alone.step(&named, Some(3000), 0).is_empty());
    assert!(alone.cautioned());
    let unnamed = course(LegMethod::Rhumb, SteerTo::Port, "");
    for second in 1..=15 {
        alone.step(&unnamed, Some(0), second * 1000);
    }
    assert!(!alone.cautioned());
}

#[test]
fn an_old_speed_is_left_out_of_what_is_said() {
    let mut p = boat();
    p.set_course_output(Some((0, vec![CourseSentence::Rmb])))
        .unwrap();
    line(
        &mut p,
        0,
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W",
    );
    p.tick(ms(0));
    go_to(&mut p, "MARK", 0);
    let closing = |said: &[String]| match said.first().map(|s| parse(s).unwrap()) {
        Some(Said::Rmb(Rmb {
            status: Validity::Valid(d),
            ..
        })) => d.closing_velocity,
        other => panic!("{other:?}"),
    };
    assert!(closing(&at(&mut p, 1000)).is_some());
    assert!(closing(&at(&mut p, 3000)).is_none());
}

#[test]
fn the_output_is_not_passed_on_to_a_connection_that_takes_the_place_of_the_chosen_one() {
    let mut p = steering();
    at(&mut p, 100);
    p.remove(0);
    assert_eq!(p.course_output(), None);
    let id = p.add(&crate::inputs::Source::default()).unwrap();
    assert_eq!(id, 0);
    for second in 1..20 {
        fix(&mut p, second * 1000);
        p.tick(ms(second * 1000));
        assert!(p.take_output().is_empty());
    }
    assert_eq!(cautions(&p), 1);
}

#[test]
fn a_course_that_a_replay_moved_waits_for_the_skipper() {
    let mut p = steering();
    p.set_replaying(true);
    at(&mut p, 100);
    p.set_replaying(false);
    for millis in [200, 2000, 9000] {
        assert!(at(&mut p, millis).is_empty());
    }
    go_to(&mut p, "MARK", 9000);
    assert!(!at(&mut p, 9100).is_empty());
}

#[test]
fn choosing_again_keeps_the_caution_for_a_course_that_a_replay_moved() {
    let mut p = steering();
    p.set_replaying(true);
    at(&mut p, 100);
    p.set_replaying(false);
    at(&mut p, 200);
    p.set_course_output(Some((0, vec![CourseSentence::Xte])))
        .unwrap();
    assert!(at(&mut p, 300).is_empty());
    assert_eq!(cautions(&p), 1);
}

#[test]
fn choosing_other_sentences_keeps_the_caution_that_is_up() {
    let mut p = steering();
    at(&mut p, 100);
    p.output_unsent(ms(100));
    at(&mut p, 200);
    p.set_course_output(Some((0, vec![CourseSentence::Xte])))
        .unwrap();
    at(&mut p, 300);
    assert_eq!(cautions(&p), 1);
    p.set_course_output(None).unwrap();
    at(&mut p, 400);
    assert_eq!(cautions(&p), 0);
}

// SPEC-0203, criterion 10: nothing is sent along a leg that keeps less than passage does.
#[test]
fn no_course_is_sent_along_close_quarters_or_below_a_minimum() {
    let of = |set| {
        let mut course = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
        course.margins = Some(LegMargins {
            set,
            warnings: Vec::new(),
        });
        course
    };
    let mut alone = Alone::new(&ALL);
    for (millis, set, sent) in [
        (0, LegSet::Passage, true),
        (2_000, LegSet::CloseQuarters, false),
        (4_000, LegSet::Passage, true),
        (6_000, LegSet::BelowMinimum, false),
    ] {
        let said = alone.step(&of(set), Some(100), millis);
        assert_eq!(!said.is_empty(), sent, "{set:?}: {said:?}");
        assert!(!alone.cautioned(), "{set:?}");
    }
    let quiet = alone.output.state(CourseSentence::Xte);
    assert_eq!(quiet, engine_api::OutputState::Waiting);
}
