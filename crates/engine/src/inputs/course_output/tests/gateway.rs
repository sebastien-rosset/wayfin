//! SPEC-0152: the course as NMEA 2000 messages on a gateway.

use engine_api::utc_millis;
use ingest::n2k::pgn::{Value, decode};
use ingest::n2k::stream::GatewayFormat;
use ingest::output::{Outgoing, OutputMessage};

use super::*;

const MESSAGES: [CourseSentence; 3] = [
    CourseSentence::Xte,
    CourseSentence::Navigation,
    CourseSentence::Route,
];

/// A GPS on connection 0 and an Actisense gateway on connection 1, going to MARK with these chosen.
fn steering(chosen: &[CourseSentence]) -> Pipeline {
    let mut p = Pipeline::with_formats(
        &["gps".to_owned(), "bus".to_owned()],
        &[None, Some(GatewayFormat::ActisenseBinary)],
    );
    moving(&mut p, 0);
    p.tick(ms(0));
    p.set_course_output(Some((1, chosen.to_vec()))).unwrap();
    go_to(&mut p, "MARK", 0);
    p
}

/// A position, date, time, course and speed that close on MARK.
fn moving(p: &mut Pipeline, millis: u64) {
    line(
        p,
        millis,
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,045.0,230394,003.1,W",
    );
}

fn said(p: &mut Pipeline, millis: u64) -> Vec<OutputMessage> {
    p.tick(ms(millis));
    p.take_output()
        .into_iter()
        .map(|ready| {
            assert_eq!(ready.connection, 1);
            match ready.outgoing {
                Outgoing::Message(message) => message,
                Outgoing::Sentence(sentence) => panic!("{}", sentence.as_str()),
            }
        })
        .collect()
}

fn number(message: &OutputMessage, id: &str) -> Option<f64> {
    let decoded = decode(message.pgn(), message.data()).expect("decodes");
    let field = decoded.fields.iter().find(|f| f.info.id == id)?;
    match field.value {
        Value::Number(n) => Some(n),
        _ => None,
    }
}

fn pgns(messages: &[OutputMessage]) -> Vec<u32> {
    messages.iter().map(OutputMessage::pgn).collect()
}

#[test]
fn the_chosen_messages_say_the_course() {
    let mut p = steering(&MESSAGES);
    let first = said(&mut p, 100);
    assert_eq!(pgns(&first), [129_283, 129_284, 129_285]);
    let course = p.course().1.expect("a course");
    let values = course.values.expect("values");
    let near = |got: Option<f64>, want: f64, within: f64| {
        assert!(
            got.is_some_and(|got| (got - want).abs() < within),
            "{got:?} {want}"
        );
    };
    let side = match values.steer {
        Some(SteerTo::Port) => values.cross_track,
        _ => -values.cross_track,
    };
    near(number(&first[0], "xte"), side, 0.01);
    let data = &first[1];
    near(number(data, "distanceToWaypoint"), values.distance, 0.01);
    near(
        number(data, "bearingPositionToDestinationWaypoint"),
        values.bearing.radians(),
        0.001,
    );
    near(
        number(data, "bearingOriginToDestinationWaypoint"),
        values.track.radians(),
        0.001,
    );
    near(
        number(data, "destinationLatitude"),
        48.2f64.to_radians(),
        0.000_001,
    );
    near(
        number(data, "waypointClosingVelocity"),
        values.closing_speed.expect("closing"),
        0.01,
    );
    // The time of arrival: the time of the fix, what has passed since, and the time to go.
    let fix = utc_millis("1994-03-23T12:35:19Z").expect("a time") as f64 / 1000.0;
    let arrives = fix + 0.1 + values.time_to_go.expect("closing");
    let date = number(data, "etaDate").expect("date");
    let seconds = number(data, "etaTime").expect("time");
    near(Some(date * 86_400.0 + seconds), arrives, 1.0);
    // The route message is paced as waypoint names are.
    moving(&mut p, 1100);
    assert_eq!(pgns(&said(&mut p, 1100)), [129_283, 129_284]);
    assert_eq!(cautions(&p), 0);
}

#[test]
fn a_boat_that_is_not_closing_has_no_time_of_arrival() {
    let mut p = steering(&[CourseSentence::Navigation]);
    line(
        &mut p,
        100,
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,225.0,230394,003.1,W",
    );
    let messages = said(&mut p, 100);
    assert_eq!(pgns(&messages), [129_284]);
    assert_eq!(number(&messages[0], "etaDate"), None);
    assert_eq!(number(&messages[0], "etaTime"), None);
}

#[test]
fn an_old_position_stops_the_messages_with_a_caution() {
    let mut p = steering(&MESSAGES);
    said(&mut p, 100);
    assert!(said(&mut p, 2500).is_empty());
    assert_eq!(cautions(&p), 1);
}

#[test]
fn a_connection_takes_only_what_it_can_carry() {
    let mut p = steering(&MESSAGES);
    for (connection, chosen) in [
        (0, CourseSentence::Navigation),
        (0, CourseSentence::Route),
        (1, CourseSentence::Apb),
        (1, CourseSentence::Waypoint),
    ] {
        assert!(
            p.set_course_output(Some((connection, vec![chosen])))
                .is_err(),
            "{connection} {chosen:?}"
        );
    }
}
