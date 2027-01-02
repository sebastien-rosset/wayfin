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
    p.set_course_bearings(CourseBearings::True);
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
                Outgoing::Frames(frames) => panic!("{frames:?}"),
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

#[test]
fn the_side_of_the_cross_track_error_is_that_of_the_boat() {
    // The leg runs north-east from 48 07 N 11 31 E to MARK. A boat south-east of it steers to port,
    // which is positive, and one north-west of it steers to starboard.
    for (position, sign) in [
        ("4807.038,N,01134.000,E", 1.0),
        ("4811.000,N,01131.000,E", -1.0),
    ] {
        let mut p = steering(&[CourseSentence::Xte]);
        // Ten minutes on, so that the boat can have sailed there.
        p.tick(ms(599_900));
        line(
            &mut p,
            600_000,
            &format!("GPRMC,124519,A,{position},022.4,045.0,230394,003.1,W"),
        );
        let messages = said(&mut p, 600_000);
        let xte = number(&messages[0], "xte").expect("xte");
        assert!(xte * sign > 1000.0, "{position}: {xte}");
    }
}

/// An output of its own on a gateway, stepped once with this course at this date and time.
fn alone(course: &ActiveCourse, utc: Option<i64>) -> Vec<OutputMessage> {
    let mut output = CourseOutput::default();
    output.set_bearings(CourseBearings::True);
    output.choose_gateway((1, MESSAGES.to_vec()));
    output.set_clock(utc);
    let mut alerts = Alerts::default();
    output.step(
        Some(course),
        Some(Duration::ZERO),
        false,
        &mut alerts,
        ms(0),
    );
    output
        .take()
        .into_iter()
        .map(|ready| match ready.outgoing {
            Outgoing::Message(message) => message,
            Outgoing::Sentence(sentence) => panic!("{}", sentence.as_str()),
            Outgoing::Frames(frames) => panic!("{frames:?}"),
        })
        .collect()
}

#[test]
fn navigation_and_route_say_each_value_of_the_course() {
    for (method, calculation, arrived) in [
        (LegMethod::GreatCircle, 0, false),
        (LegMethod::Rhumb, 1, true),
    ] {
        let mut told = course(method, SteerTo::Starboard, "MARK");
        told.arrived = arrived;
        let messages = alone(&told, None);
        assert_eq!(pgns(&messages), [129_283, 129_284, 129_285]);
        let near = |got: Option<f64>, want: f64| {
            assert!(
                got.is_some_and(|got| (got - want).abs() < 0.01),
                "{got:?} {want}"
            );
        };
        near(number(&messages[0], "xte"), -185.2);
        let data = decode(129_284, messages[1].data()).expect("decodes");
        let code = |id: &str| {
            let field = data.fields.iter().find(|f| f.info.id == id);
            field.map(|f| format!("{:?}", f.value))
        };
        let arrived = format!("Code({})", u8::from(arrived));
        assert_eq!(
            code("calculationType"),
            Some(format!("Code({calculation})"))
        );
        assert_eq!(code("arrivalCircleEntered"), Some(arrived.clone()));
        assert_eq!(code("perpendicularCrossed"), Some(arrived));
        near(number(&messages[1], "distanceToWaypoint"), 1852.0);
        near(
            number(&messages[1], "bearingPositionToDestinationWaypoint"),
            45f64.to_radians(),
        );
        near(
            number(&messages[1], "bearingOriginToDestinationWaypoint"),
            50f64.to_radians(),
        );
        near(
            number(&messages[1], "destinationLatitude"),
            told.destination.position.latitude_degrees().to_radians(),
        );
        near(
            number(&messages[1], "destinationLongitude"),
            told.destination.position.longitude_degrees().to_radians(),
        );
        // The start of the leg comes first and has no name; MARK follows.
        let route = decode(129_285, messages[2].data()).expect("decodes");
        let all = |id: &str| -> Vec<String> {
            route
                .fields
                .iter()
                .filter(|f| f.info.id == id)
                .map(|f| format!("{:?}", f.value))
                .collect()
        };
        let names = all("wpName");
        assert_eq!(names.len(), 2);
        assert!(
            !names[0].contains("MARK") && names[1].contains("MARK"),
            "{names:?}"
        );
        let latitudes = all("wpLatitude");
        assert_ne!(latitudes[0], latitudes[1]);
    }
}

#[test]
fn without_a_date_and_time_there_is_no_time_of_arrival() {
    let mut told = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    if let Some(values) = told.values.as_mut() {
        values.time_to_go = Some(600.0);
    }
    let without = alone(&told, None);
    assert_eq!(number(&without[1], "etaDate"), None);
    assert_eq!(number(&without[1], "etaTime"), None);
    // Ten minutes before midnight is the next day on arrival.
    let midnight = utc_millis("1994-03-24T00:00:00Z").expect("a time");
    let with = alone(&told, Some(midnight - 300_000));
    assert_eq!(number(&with[1], "etaTime"), Some(300.0));
    assert_eq!(number(&with[1], "etaDate"), Some(8848.0));
}

#[test]
fn restored_replayed_and_unwritten_behave_as_for_sentences() {
    let mut p = steering(&MESSAGES);
    said(&mut p, 100);
    p.output_unsent(ms(100));
    moving(&mut p, 200);
    said(&mut p, 200);
    assert_eq!(cautions(&p), 1);

    let mut p = steering(&MESSAGES);
    p.set_replaying(true);
    moving(&mut p, 100);
    assert!(said(&mut p, 100).is_empty());
    assert_eq!(cautions(&p), 1);

    let mut restored = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    restored.restored = true;
    assert!(alone(&restored, None).is_empty());
}

#[test]
fn a_course_from_the_gateway_written_to_is_not_taken() {
    // Cross track error, as the gateway hands on what another device said.
    let payload = [0xFF, 0x00, 0x10, 0x27, 0x00, 0x00, 0xFF, 0xFF];
    let mut body = vec![0x93, 19, 3, 0x03, 0xF9, 0x01, 0xFF, 0x23, 0, 0, 0, 0, 8];
    body.extend_from_slice(&payload);
    let sum = body.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    body.push(sum.wrapping_neg());
    for chosen in [false, true] {
        let mut p = steering(&MESSAGES);
        if !chosen {
            p.set_course_output(None).unwrap();
        }
        p.handle(&Event::Line {
            connection: 1,
            at: Duration::from_millis(100),
            sender: None,
            bytes: body.clone(),
        });
        p.tick(ms(200));
        let heard = p.cell().load().received_course(ms(200));
        assert_eq!(heard.is_none(), chosen, "{heard:?}");
    }
}
