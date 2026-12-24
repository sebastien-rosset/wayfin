use proptest::prelude::*;

use super::*;
use engine_api::{Leg, LegMethod, RoutePoint};
use geodesy::Position;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn id(digit: char) -> Id {
    Id::parse(&digit.to_string().repeat(32)).expect("id")
}

fn gpx(body: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><gpx version="1.1" creator="x" xmlns="http://www.topografix.com/GPX/1/1">{body}</gpx>"#
    )
    .into_bytes()
}

fn read_body(body: &str) -> Document {
    read(&gpx(body)).expect("read")
}

#[test]
fn another_tools_waypoint_and_route_are_read() {
    let d = read_body(
        r#"<wpt lat="37.8" lon="-122.4"><ele>3</ele><name>A &amp; B&#33;</name><cmt>from cmt</cmt><sym>Anchor</sym></wpt>
        <rte><name>R</name><desc><![CDATA[a <note>]]></desc>
          <rtept lat="1" lon="2"><name>one</name><desc>lost</desc></rtept>
          <rtept lat="3" lon="4"/>
        </rte>
        <trk><trkseg><trkpt lat="1" lon="1"/></trkseg></trk>"#,
    );
    assert_eq!(d.waypoints.len(), 1);
    assert_eq!(d.waypoints[0].id, None);
    assert_eq!(d.waypoints[0].data.name, "A & B!");
    assert_eq!(d.waypoints[0].data.note, "from cmt");
    assert_eq!(d.waypoints[0].data.position, at(37.8, -122.4));
    let route = &d.routes[0].data;
    assert_eq!(
        (route.name.as_str(), route.note.as_str()),
        ("R", "a <note>")
    );
    assert_eq!(route.points.len(), 2);
    assert_eq!(route.points[0].name, "one");
    assert_eq!(route.points[1].name, "");
    assert_eq!(route.points[1].leg, Leg::default());
    assert_eq!(d.tracks, 1);
    // ele, sym and the point's desc.
    assert_eq!(d.dropped, 3);
    assert!(d.skipped.is_empty());
}

#[test]
fn version_1_0_and_a_prefixed_namespace_are_read() {
    let text = br#"<g:gpx version="1.0" xmlns:g="http://www.topografix.com/GPX/1/0"><g:wpt lat="1" lon="2"><g:name>n</g:name><g:desc>d</g:desc></g:wpt></g:gpx>"#;
    let d = read(text).expect("read");
    assert_eq!(d.waypoints[0].data.name, "n");
    assert_eq!(d.waypoints[0].data.note, "d");
}

#[test]
fn a_missing_name_is_given_by_the_place_in_the_file() {
    let d = read_body(
        r#"<wpt lat="1" lon="2"/><wpt lat="1" lon="2"><name> </name></wpt><rte><rtept lat="1" lon="2"/></rte>"#,
    );
    assert_eq!(d.waypoints[0].data.name, "Waypoint 1");
    assert_eq!(d.waypoints[1].data.name, "Waypoint 2");
    assert_eq!(d.routes[0].data.name, "Route 1");
}

#[test]
fn what_cannot_be_kept_is_skipped_whole_and_said() {
    let long = "a".repeat(201);
    let d = read_body(&format!(
        r#"<wpt lat="91" lon="2"/><wpt lat="1"/><wpt lat="x" lon="2"/><wpt lat="1" lon="181"/><wpt lat="1" lon="2"><name>{long}</name></wpt>
        <rte><name>hole</name><rtept lat="1" lon="2"/><rtept lat="NaN" lon="2"/></rte>
        <rte><name>empty</name></rte>
        <wpt lat="1" lon="2"><name>good</name></wpt>"#
    ));
    assert_eq!(d.waypoints.len(), 1);
    assert!(d.routes.is_empty());
    assert_eq!(d.skipped.len(), 7, "{:?}", d.skipped);
}

#[test]
fn a_file_that_is_not_sound_is_refused() {
    let refused = |bytes: &[u8]| read(bytes).expect_err("refused");
    assert_eq!(
        refused(br#"<!DOCTYPE gpx [<!ENTITY a "b">]><gpx/>"#),
        Refused::DocumentType
    );
    assert_eq!(refused(&[b'<', 0xff, b'>']), Refused::NotUtf8);
    assert_eq!(refused(&vec![b' '; MAX_BYTES + 1]), Refused::TooLarge);
    for bad in [
        "",
        "text",
        "<kml/>",
        "<gpx>",
        "<gpx></gpx><gpx/>",
        "<gpx></wpt></gpx>",
        "<gpx/>text",
        "<gpx><wpt lat='1' lat='2' lon='3'/></gpx>",
        "<gpx><wpt lat='1' lon='2'><name>&nope;</name></wpt></gpx>",
        "<gpx><wpt lat='1' lon='2'><name>&#1;</name></wpt></gpx>",
        "<gpx><name>\u{1}</name></gpx>",
    ] {
        assert!(
            matches!(refused(bad.as_bytes()), Refused::NotGpx(_)),
            "{bad:?}"
        );
    }
    let deep = format!("<gpx>{}{}</gpx>", "<a>".repeat(1000), "</a>".repeat(1000));
    assert!(matches!(refused(deep.as_bytes()), Refused::NotGpx(_)));
}

#[test]
fn too_many_points_refuse_the_file() {
    let points = "<wpt lat='1' lon='2'/>".repeat(MAX_FILE_POINTS + 1);
    assert_eq!(
        read(&gpx(&points)).expect_err("refused"),
        Refused::TooManyPoints
    );
}

#[test]
fn what_is_written_is_gpx_1_1() {
    let text = write(&[], &[]);
    assert!(text.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
    assert!(text.contains(r#"version="1.1" creator="engine""#));
    assert!(text.contains(r#"xmlns="http://www.topografix.com/GPX/1/1""#));
    assert_eq!(read(text.as_bytes()).expect("read"), Document::default());
}

fn document() -> (Vec<Item<Waypoint>>, Vec<Item<Route>>) {
    let waypoints = vec![Item {
        id: Some(id('1')),
        data: Waypoint {
            name: " <Cove> & \"rock\"\r\n".to_owned(),
            position: at(-33.123_456_789, 180.0),
            note: "two\nlines ]]>".to_owned(),
        },
    }];
    let routes = vec![Item {
        id: Some(id('2')),
        data: Route {
            name: "Home".to_owned(),
            note: String::new(),
            points: vec![
                RoutePoint {
                    position: at(1.0, 2.0),
                    name: String::new(),
                    waypoint: Some(id('1')),
                    leg: Leg::default(),
                },
                RoutePoint {
                    position: at(0.000_000_01, -179.999),
                    name: "b".to_owned(),
                    waypoint: None,
                    leg: Leg {
                        method: LegMethod::GreatCircle,
                        arrival_radius: Some(50.5),
                        cross_track_limit: Some(185.2),
                    },
                },
            ],
        },
    }];
    (waypoints, routes)
}

#[test]
fn every_field_comes_back() {
    let (waypoints, routes) = document();
    let text = write(&waypoints, &routes);
    assert!(text.contains(NAMESPACE));
    // GPX has longitudes below 180.
    assert!(text.contains(r#"lon="-180""#));
    let d = read(text.as_bytes()).expect("read");
    assert_eq!(d.waypoints, waypoints);
    assert_eq!(d.routes, routes);
    assert_eq!((d.dropped, d.tracks, d.skipped.len()), (0, 0, 0));
}

proptest! {
    #[test]
    fn any_bytes_are_read_without_a_panic(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        let _ = read(&bytes);
    }

    #[test]
    fn any_saved_text_and_position_come_back(
        name in "[^\\x00-\\x1f\\u{fffe}\\u{ffff}]{0,30}[a-z]",
        note in "[^\\x00-\\x08\\x0b\\x0c\\x0e-\\x1f\\u{fffe}\\u{ffff}]{0,40}",
        latitude in -90.0..=90.0f64,
        longitude in -180.0..=180.0f64,
    ) {
        let waypoints = vec![Item {
            id: None,
            data: Waypoint { name, position: at(latitude, longitude), note },
        }];
        let d = read(write(&waypoints, &[]).as_bytes()).expect("read");
        prop_assert_eq!(d.waypoints, waypoints);
    }
}

#[test]
fn a_hostile_file_is_bounded() {
    let many = "<rte/>".repeat(5000);
    assert_eq!(read_body(&many).skipped.len(), 1001);
    let attributes: String = (0..10_000).map(|i| format!(" a{i}='1'")).collect();
    let wide = format!("<gpx><wpt{attributes}/></gpx>");
    assert!(matches!(read(wide.as_bytes()), Err(Refused::NotGpx(_))));
}

#[test]
fn a_leg_setting_that_cannot_be_read_skips_the_route() {
    for leg in [
        r#"method="greatcircle""#,
        r#"arrivalRadius="50m""#,
        r#"crossTrackLimit="""#,
    ] {
        let d = read_body(&format!(
            r#"<rte xmlns:x="urn:x-marine:gpx:1"><rtept lat="1" lon="2"/><rtept lat="1" lon="3"><extensions><x:leg {leg}/></extensions></rtept></rte>"#
        ));
        assert!(d.routes.is_empty(), "{leg}");
        assert_eq!(d.skipped.len(), 1, "{leg}");
    }
}

#[test]
fn a_track_is_written_point_by_point_in_its_segments() {
    let at = |latitude, longitude| {
        geodesy::Position::from_degrees(latitude, longitude).expect("position")
    };
    let mut out = Vec::new();
    let mut track = TrackWriter::new(&mut out, "a<b");
    track
        .point(at(1.0, 180.0), "2026-12-24T12:00:00Z", false)
        .expect("point");
    track
        .point(at(2.0, 3.0), "2026-12-24T12:00:10Z", false)
        .expect("point");
    track
        .point(at(4.0, 5.0), "2026-12-24T13:00:00Z", true)
        .expect("point");
    assert_eq!(track.finish().expect("finished"), 3);
    let text = String::from_utf8(out).expect("UTF-8");
    assert!(
        text.contains("<name>a&lt;b 2026-12-24T12:00:00Z</name>"),
        "{text}"
    );
    assert!(text.contains(r#"lon="-180""#), "{}", text.len());
    assert_eq!(text.matches("<trkseg>").count(), 2);
    let read = read(text.as_bytes()).expect("well formed");
    assert_eq!(read.tracks, 1);

    let mut nothing = Vec::new();
    assert_eq!(
        TrackWriter::new(&mut nothing, "n")
            .finish()
            .expect("finished"),
        0
    );
    assert!(nothing.is_empty());
}
