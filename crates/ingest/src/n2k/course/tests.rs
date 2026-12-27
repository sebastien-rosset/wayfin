use core::f64::consts::TAU;

use geodesy::{Angle, Position};

use super::{
    Arrival, CROSS_TRACK_ERROR, Calculation, NAVIGATION_DATA, Navigation, ROUTE_INFORMATION,
    Waypoint, cross_track_error, navigation_data, route_information,
};
use crate::n2k::pgn::{Value, decode};
use crate::nmea0183::parse::BearingReference;

fn leg() -> Navigation {
    Navigation {
        distance: 1852.0,
        calculation: Calculation::Rhumbline,
        arrived: false,
        reference: BearingReference::True,
        leg_bearing: Angle::from_degrees(90.0),
        bearing: Angle::from_degrees(95.0),
        destination: Position::from_degrees(48.2, -11.6).expect("position"),
        closing_speed: Some(2.5),
        arrival: Some(Arrival {
            date: 20_813,
            seconds: 45_296.0,
        }),
    }
}

fn value(pgn: u32, payload: &[u8], id: &str) -> Value<'static> {
    let decoded = decode(pgn, payload).expect("decodes");
    let field = decoded.fields.iter().find(|f| f.info.id == id);
    match &field.expect("field").value {
        Value::Number(n) => Value::Number(*n),
        Value::Code(c) => Value::Code(*c),
        Value::Unknown => Value::Unknown,
        other => Value::Text(format!("{other:?}")),
    }
}

fn number(pgn: u32, payload: &[u8], id: &str) -> f64 {
    match value(pgn, payload, id) {
        Value::Number(n) => n,
        _ => f64::NAN,
    }
}

#[test]
fn the_cross_track_error_is_positive_to_port_and_live() {
    for to_port in [12.34, -12.34, 0.0] {
        let payload = cross_track_error(9, to_port).expect("written");
        assert_eq!(payload.len(), 8);
        let read = |id| value(CROSS_TRACK_ERROR, &payload, id);
        assert!((number(CROSS_TRACK_ERROR, &payload, "xte") - to_port).abs() < 0.006);
        assert_eq!(read("sid"), Value::Number(9.0));
        assert_eq!(read("xteMode"), Value::Code(0));
        assert_eq!(read("navigationTerminated"), Value::Code(0));
    }
}

#[test]
fn navigation_data_says_the_leg() {
    let payload = navigation_data(9, &leg()).expect("written");
    let n = |id: &str| number(NAVIGATION_DATA, &payload, id);
    let code = |id| value(NAVIGATION_DATA, &payload, id);
    assert!((n("distanceToWaypoint") - 1852.0).abs() < 0.006);
    assert_eq!(code("courseBearingReference"), Value::Code(0));
    assert_eq!(code("perpendicularCrossed"), Value::Code(0));
    assert_eq!(code("arrivalCircleEntered"), Value::Code(0));
    assert_eq!(code("calculationType"), Value::Code(1));
    let near = |id: &str, degrees: f64| (n(id) - degrees.to_radians()).abs() < 0.0001;
    assert!(near("bearingOriginToDestinationWaypoint", 90.0));
    assert!(near("bearingPositionToDestinationWaypoint", 95.0));
    assert!(near("destinationLatitude", 48.2));
    assert!(near("destinationLongitude", -11.6));
    assert!((n("waypointClosingVelocity") - 2.5).abs() < 0.006);
    assert!((n("etaTime") - 45_296.0).abs() < 0.001);
    assert!((n("etaDate") - 20_813.0).abs() < 0.5);
    assert!((n("originWaypointNumber") - 0.0).abs() < 0.5);
    assert!((n("destinationWaypointNumber") - 1.0).abs() < 0.5);
}

#[test]
fn arrival_and_an_unknown_closing_speed_are_said_so() {
    let mut said = leg();
    said.arrived = true;
    said.calculation = Calculation::GreatCircle;
    said.closing_speed = None;
    said.arrival = None;
    let payload = navigation_data(0, &said).expect("written");
    let code = |id| value(NAVIGATION_DATA, &payload, id);
    assert_eq!(code("perpendicularCrossed"), Value::Code(1));
    assert_eq!(code("arrivalCircleEntered"), Value::Code(1));
    assert_eq!(code("calculationType"), Value::Code(0));
    assert_eq!(code("waypointClosingVelocity"), Value::Unknown);
    assert_eq!(code("etaTime"), Value::Unknown);
    assert_eq!(code("etaDate"), Value::Unknown);
}

#[test]
fn a_bearing_that_rounds_to_a_full_turn_is_north() {
    for radians in [TAU - 1e-6, TAU, -1e-9, 0.0] {
        let mut said = leg();
        said.bearing = Angle::from_radians(radians);
        said.leg_bearing = Angle::from_radians(radians);
        let payload = navigation_data(0, &said).expect("written");
        for id in [
            "bearingOriginToDestinationWaypoint",
            "bearingPositionToDestinationWaypoint",
        ] {
            assert_eq!(number(NAVIGATION_DATA, &payload, id), 0.0, "{radians}");
        }
    }
}

#[test]
fn what_cannot_be_said_is_an_error() {
    assert!(cross_track_error(0, f64::NAN).is_err());
    assert!(cross_track_error(0, 1e9).is_err());
    assert!(cross_track_error(253, 0.0).is_err());
    let mut said = leg();
    said.distance = -1.0;
    assert!(navigation_data(0, &said).is_err());
    let mut said = leg();
    said.closing_speed = Some(1e6);
    assert!(navigation_data(0, &said).is_err());
    let mut said = leg();
    said.bearing = Angle::from_radians(f64::NAN);
    assert!(navigation_data(0, &said).is_err());
}

fn end(name: &str, latitude: f64) -> Waypoint<'_> {
    Waypoint {
        name,
        position: Position::from_degrees(latitude, -11.6).expect("position"),
    }
}

fn texts(payload: &[u8], id: &str) -> Vec<String> {
    let decoded = decode(ROUTE_INFORMATION, payload).expect("decodes");
    decoded
        .fields
        .iter()
        .filter(|f| f.info.id == id)
        .map(|f| match &f.value {
            Value::Text(text) => text.clone(),
            Value::Number(n) => n.to_string(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_route_message_names_the_route_and_both_ends_of_the_leg() {
    let payload =
        route_information("Home", &end("Buoy", 48.0), &end("Pier", 48.2)).expect("written");
    assert_eq!(texts(&payload, "routeName"), ["Home"]);
    assert_eq!(texts(&payload, "nitems"), ["2"]);
    assert_eq!(texts(&payload, "wpId"), ["0", "1"]);
    assert_eq!(texts(&payload, "wpName"), ["Buoy", "Pier"]);
    let latitudes: Vec<f64> = texts(&payload, "wpLatitude")
        .iter()
        .filter_map(|t| t.parse().ok())
        .collect();
    assert!((latitudes[1] - 48.2_f64.to_radians()).abs() < 1e-6);
}

#[test]
fn a_long_name_is_cut_and_the_message_still_fits() {
    let long = "é".repeat(200);
    let payload = route_information(&long, &end(&long, 48.0), &end(&long, 48.2)).expect("written");
    assert!(payload.len() <= 223, "{}", payload.len());
    assert_eq!(texts(&payload, "wpName")[0], "é".repeat(24));
    // Characters of two units are cut by units.
    let wide = "\u{26F5}\u{1F6A2}".repeat(40);
    let payload = route_information(&wide, &end(&wide, 48.0), &end(&wide, 48.2)).expect("written");
    assert!(payload.len() <= 223, "{}", payload.len());
    // What a text cannot end with is dropped from the end.
    let payload = route_information("A@", &end("B\0", 48.0), &end("", 48.2)).expect("written");
    assert_eq!(texts(&payload, "routeName"), ["A"]);
    assert_eq!(texts(&payload, "wpName"), ["B", ""]);
}

// SPEC-0170 criterion 10.
#[test]
fn navigation_data_names_the_reference_of_its_bearings() {
    for (reference, code) in [(BearingReference::True, 0), (BearingReference::Magnetic, 1)] {
        let mut said = leg();
        said.reference = reference;
        let payload = navigation_data(0, &said).expect("written");
        let read = value(NAVIGATION_DATA, &payload, "courseBearingReference");
        assert_eq!(read, Value::Code(code));
        let bearing = number(
            NAVIGATION_DATA,
            &payload,
            "bearingPositionToDestinationWaypoint",
        );
        assert!((bearing - 95.0_f64.to_radians()).abs() < 0.0001);
    }
}
