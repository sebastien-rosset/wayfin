//! SPEC-0373, criteria 1 to 6.

use super::*;

fn file(version: &str, body: &str) -> String {
    format!(r#"<route version="1.1" xmlns="http://www.cirm.org/RTZ/{version}">{body}</route>"#)
}

const WAYPOINTS: &str = r#"<routeInfo routeName="Skagen &amp; back"/>
<waypoints>
  <defaultWaypoint radius="0.2"><leg portsideXTD="0.17" starboardXTD="0.31" geometryType="Orthodrome"/></defaultWaypoint>
  <waypoint id="3" name="Out"><position lat="53.01323" lon="8.92837"/><leg portsideXTD="0.01"/></waypoint>
  <waypoint id="45"><position lat="53.05134" lon="8.85097"/></waypoint>
  <waypoint id="25"><position lat="53.14133" lon="8.80325"/><leg starboardXTD="0.1" geometryType="Loxodrome"/></waypoint>
  <waypoint id="7"><position lat="53.2" lon="8.8"/><leg portsideXTD="0" starboardXTD="0"/></waypoint>
</waypoints>
<schedules><schedule id="1"/></schedules>"#;

fn route(text: &str) -> Route {
    let document = read(text.as_bytes()).expect("read");
    assert_eq!(document.skipped, Vec::<String>::new());
    document.routes.into_iter().next().expect("a route").data
}

// Criteria 1, 2 and 4.
#[test]
fn a_route_is_read_with_the_defaults_of_its_file() {
    for version in VERSIONS {
        let text = file(version, WAYPOINTS);
        assert!(is_rtz(text.as_bytes()));
        let document = read(text.as_bytes()).expect("read");
        assert_eq!(document.dropped, 1);
        let route = route(&text);
        assert_eq!(route.name, "Skagen & back");
        let legs: Vec<_> = route
            .points
            .iter()
            .map(|p| (p.leg.method, p.leg.cross_track_limit))
            .collect();
        assert_eq!(
            legs,
            [
                (LegMethod::Rhumb, None),
                (LegMethod::GreatCircle, Some(0.17 * 1852.0)),
                (LegMethod::Rhumb, Some(0.1 * 1852.0)),
                // Both distances 0 is no limit, not the default's.
                (LegMethod::GreatCircle, None),
            ]
        );
        assert_eq!(route.points[0].name, "Out");
        assert_eq!(route.points[0].position.latitude_degrees(), 53.01323);
    }
}

#[test]
fn a_route_with_no_name_has_one() {
    let text = file(
        "1/0",
        r#"<waypoints><waypoint id="1"><position lat="1" lon="2"/></waypoint></waypoints>"#,
    );
    assert_eq!(route(&text).name, "Route");
}

// Criterion 3.
#[test]
fn a_route_that_cannot_be_read_whole_is_not_taken() {
    let one = |waypoint: &str| file("1/1", &format!("<waypoints>{waypoint}</waypoints>"));
    for text in [
        one(""),
        one(r#"<waypoint id="1"/>"#),
        one(r#"<waypoint id="1"><position lat="91" lon="0"/></waypoint>"#),
        one(r#"<waypoint id="1"><position lat="0" lon="181"/></waypoint>"#),
        one(r#"<waypoint id="1"><position lat="0" lon="0"/><leg portsideXTD="-1"/></waypoint>"#),
        one(r#"<waypoint id="1"><position lat="0" lon="0"/><leg geometryType="Oval"/></waypoint>"#),
    ] {
        let document = read(text.as_bytes()).expect("read");
        assert!(document.routes.is_empty(), "{text}");
        assert_eq!(document.skipped.len(), 1, "{text}");
    }
}

// Criterion 5.
#[test]
fn a_file_that_is_not_a_route_is_refused() {
    for text in [
        "",
        "<gpx/>",
        "<route/>",
        r#"<route xmlns="http://www.cirm.org/RTZ/9/9"/>"#,
        r#"<route xmlns="http://www.cirm.org/RTZ/1/1">"#,
        r#"<route xmlns="http://www.cirm.org/RTZ/1/1"/><route xmlns="http://www.cirm.org/RTZ/1/1"/>"#,
        r#"<!DOCTYPE route><route xmlns="http://www.cirm.org/RTZ/1/1"/>"#,
    ] {
        assert!(read(text.as_bytes()).is_err(), "{text}");
    }
    assert!(!is_rtz(b"<gpx/>"));
    assert!(!is_rtz(&[0xff]));
}

// Criterion 6.
#[test]
fn what_is_written_is_read_back() {
    let mut first = route(&file("1/1", WAYPOINTS));
    first.name = "<\"A&B'>".to_owned();
    first.points[1].name = "Buoy".to_owned();
    // Too wide for RTZ to say.
    first.points[2].leg.cross_track_limit = Some(10.0 * 1852.0);
    first.points[3].position = Position::from_degrees(0.0, 180.0).expect("a position");
    let text = write(&first);
    assert!(text.contains(r#"version="1.1""#));
    let second = route(&text);
    assert_eq!(second.name, first.name);
    assert_eq!(second.points.len(), first.points.len());
    for (n, (a, b)) in first.points.iter().zip(&second.points).enumerate() {
        assert_eq!(a.name, b.name);
        assert_eq!(a.leg.method, b.leg.method);
        assert!((a.position.latitude_degrees() - b.position.latitude_degrees()).abs() < 1e-6);
        let between = (a.position.longitude_degrees() - b.position.longitude_degrees()) % 360.0;
        assert!(between.abs() < 1e-6);
        match (n, a.leg.cross_track_limit, b.leg.cross_track_limit) {
            (2, _, limit) => assert_eq!(limit, None),
            (_, Some(a), Some(b)) => assert!((a - b).abs() < 0.01),
            (_, a, b) => assert_eq!(a, b),
        }
    }
}
