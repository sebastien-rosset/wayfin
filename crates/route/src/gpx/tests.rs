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
          <rtept lat="1" lon="2"><name>one</name><desc>abeam</desc></rtept>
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
    assert_eq!(d.tracks[0].data.name, "Track 1");
    assert_eq!(d.tracks[0].data.segments[0][0].position, at(1.0, 1.0));
    // SPEC-0103, criterion 15: what is kept for other tools.
    assert_eq!(d.waypoints[0].data.extras.elevation, Some(3.0));
    assert_eq!(d.waypoints[0].data.extras.symbol, "Anchor");
    assert_eq!(d.waypoints[0].data.extras.comment, "");
    assert_eq!(route.points[0].extras.note, "abeam");
    assert_eq!(d.dropped, 0);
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
            extras: Default::default(),
            name: " <Cove> & \"rock\"\r\n".to_owned(),
            position: at(-33.123_456_789, 180.0),
            note: "two\nlines ]]>".to_owned(),
        },
    }];
    let routes = vec![Item {
        id: Some(id('2')),
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "Home".to_owned(),
            note: String::new(),
            points: vec![
                RoutePoint {
                    extras: Default::default(),
                    position: at(1.0, 2.0),
                    name: String::new(),
                    waypoint: Some(id('1')),
                    leg: Leg::default(),
                    margins: None,
                },
                RoutePoint {
                    extras: Default::default(),
                    position: at(0.000_000_01, -179.999),
                    name: "b".to_owned(),
                    waypoint: None,
                    leg: Leg {
                        method: LegMethod::GreatCircle,
                        arrival_radius: Some(50.5),
                        cross_track_limit: Some(185.2),
                    },
                    margins: None,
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
    assert_eq!((d.dropped, d.tracks.len(), d.skipped.len()), (0, 0, 0));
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
            data: Waypoint {
 extras: Default::default(), name, position: at(latitude, longitude), note },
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

mod point_fix;
mod point_values;

/// Every field that is kept, on the three things.
const KEPT: &str = r#"
    <wpt lat="1" lon="2"><ele>-3.5</ele><time>2024-03-01T12:00:00.250Z</time><name>w</name>
      <cmt>c</cmt><desc>d</desc><link href="https://a.example/?x=1&amp;y=&quot;2&quot;"><text>A</text><type>text/html</type></link><link href="b"/>
      <sym>Flag</sym><type>mark</type></wpt>
    <rte><name>r</name><cmt>rc</cmt><desc>rd</desc><link href="r"/><type>passage</type>
      <rtept lat="3" lon="4"><ele>1</ele><time>2024-03-01T13:00:00Z</time><name>p</name><cmt>pc</cmt><desc>pd</desc>
        <link href="p"/><sym>Dot</sym><type>turn</type></rtept></rte>"#;

#[test]
fn what_is_kept_for_other_tools_comes_back_from_a_file_that_is_written() {
    // SPEC-0103, criterion 15.
    let read_first = read_body(KEPT);
    assert_eq!(read_first.dropped, 0);
    let waypoint = &read_first.waypoints[0].data;
    assert_eq!(waypoint.note, "d");
    assert_eq!(waypoint.extras.comment, "c");
    assert_eq!(waypoint.extras.time, Some(1_709_294_400_250));
    assert_eq!(waypoint.extras.links.len(), 2);
    assert_eq!(
        waypoint.extras.links[0].href,
        "https://a.example/?x=1&y=\"2\""
    );
    assert_eq!(waypoint.extras.links[0].text, "A");
    assert_eq!(waypoint.extras.links[0].kind, "text/html");
    let route = &read_first.routes[0].data;
    assert_eq!(route.extras.comment, "rc");
    assert_eq!(route.extras.kind, "passage");
    assert_eq!(route.extras.links[0].href, "r");
    let point = &route.points[0].extras;
    assert_eq!(
        (&*point.comment, &*point.note, &*point.symbol, &*point.kind),
        ("pc", "pd", "Dot", "turn")
    );
    assert_eq!(point.elevation, Some(1.0));
    let written = write(&read_first.waypoints, &read_first.routes);
    let again = read(written.as_bytes()).expect("read");
    assert_eq!(again.waypoints, read_first.waypoints);
    assert_eq!(again.routes, read_first.routes);
    assert_eq!(again.dropped, 0);
}

#[test]
fn a_kept_field_that_cannot_be_is_left_out_and_counted() {
    // SPEC-0103, criterion 16.
    let long = "x".repeat(201);
    let body = format!(
        r#"<wpt lat="1" lon="2"><ele>high</ele><time>noon</time><sym>{long}</sym><name>w</name><link/></wpt>"#
    );
    let d = read_body(&body);
    assert_eq!(d.waypoints[0].data.extras, Default::default());
    assert_eq!(d.dropped, 4);
    assert!(d.skipped.is_empty());
}

#[test]
fn the_one_link_of_version_1_0_is_a_link() {
    let d = read_body(r#"<wpt lat="1" lon="2"><url>u</url><urlname>n</urlname></wpt>"#);
    let links = &d.waypoints[0].data.extras.links;
    assert_eq!((&*links[0].href, &*links[0].text), ("u", "n"));
}

#[test]
fn only_an_elements_own_text_is_kept_and_each_field_left_out_is_counted() {
    // SPEC-0103, criterion 16.
    let d = read_body(r#"<wpt lat="1" lon="2"><name>a<x>b</x></name><ele>high</ele></wpt>"#);
    assert_eq!(d.waypoints[0].data.name, "a");
    assert_eq!(d.dropped, 1);
}

#[test]
fn a_comment_that_is_too_long_is_left_out_and_counted() {
    // SPEC-0103, criterion 16: of a waypoint with a description, a route and a route point.
    let long = "x".repeat(10_001);
    let body = format!(
        r#"<wpt lat="1" lon="2"><name>w</name><cmt>{long}</cmt><desc>d</desc></wpt>
        <rte><name>r</name><cmt>{long}</cmt><rtept lat="1" lon="2"><cmt>{long}</cmt></rtept></rte>"#
    );
    let d = read_body(&body);
    assert_eq!(d.waypoints[0].data.extras.comment, "");
    assert_eq!(d.routes[0].data.extras.comment, "");
    assert_eq!(d.routes[0].data.points[0].extras.comment, "");
    assert_eq!(d.dropped, 3);
    assert!(d.skipped.is_empty());
}

#[test]
fn a_comment_stays_a_comment_when_there_is_no_note() {
    // SPEC-0103, criteria 6 and 15.
    let mut waypoints =
        read_body(r#"<wpt lat="1" lon="2"><name>w</name><cmt>x</cmt><desc></desc></wpt>"#)
            .waypoints;
    for _ in 0..2 {
        let data = &waypoints[0].data;
        assert_eq!((&*data.note, &*data.extras.comment), ("", "x"));
        waypoints = read(write(&waypoints, &[]).as_bytes())
            .expect("read")
            .waypoints;
    }
}

#[test]
fn links_past_the_most_are_counted_and_do_not_change_those_kept() {
    // SPEC-0103, criterion 16.
    use crate::extras;
    let kept = r#"<link href="a"><text>first</text></link>"#.repeat(extras::MAX_LINKS);
    let more = r#"<link href="b"><text>later</text><type>t</type></link>"#.repeat(3);
    let d = read_body(&format!(
        r#"<wpt lat="1" lon="2"><link/>{kept}{more}</wpt>"#
    ));
    let links = &d.waypoints[0].data.extras.links;
    assert_eq!(links.len(), extras::MAX_LINKS);
    assert!(
        links
            .iter()
            .all(|l| l.href == "a" && l.text == "first" && l.kind.is_empty())
    );
    assert_eq!(d.dropped, 4);
}

#[test]
fn a_track_is_read_with_its_segments_and_times() {
    // SPEC-0103, criterion 18.
    let d = read_body(
        r#"<trk><name>Home</name><desc>x</desc>
          <trkseg><trkpt lat="1" lon="2"><ele>0</ele><time>2024-03-01T12:00:00Z</time><sat>9</sat></trkpt>
            <trkpt lat="1.5" lon="2"><time>noon</time></trkpt></trkseg>
          <trkseg/>
          <trkseg><trkpt lat="3" lon="4"/><trkpt lat="99" lon="4"/><trkpt lat="5" lon="6"/></trkseg>
        </trk><trk><trkseg/></trk>"#,
    );
    let [track] = &d.tracks[..] else {
        panic!("{:?}", d.tracks);
    };
    assert_eq!(track.data.name, "Home");
    let lengths: Vec<usize> = track.data.segments.iter().map(Vec::len).collect();
    // A point with no position ends its segment.
    assert_eq!(lengths, [2, 1, 1]);
    assert_eq!(track.data.segments[0][0].time, Some(1_709_294_400_000));
    assert_eq!(track.data.segments[0][1].time, None);
    // The time that cannot be read, and the description.
    assert_eq!(d.dropped, 2);
    assert_eq!(d.skipped.len(), 2, "{:?}", d.skipped);
}

#[test]
fn a_file_of_too_many_tracks_is_refused_and_track_points_are_not_counted_as_others() {
    // SPEC-0103, criterion 20.
    let tracks = "<trk/>".repeat(MAX_FILE_TRACKS + 1);
    assert_eq!(read(&gpx(&tracks)), Err(Refused::TooManyTracks));
    let most = "<trk/>".repeat(MAX_FILE_TRACKS);
    assert!(read(&gpx(&most)).is_ok());
    let points = r#"<trkpt lat="1" lon="2"/>"#.repeat(MAX_FILE_POINTS + 1);
    let d = read_body(&format!("<trk><trkseg>{points}</trkseg></trk>"));
    assert_eq!(d.tracks[0].data.segments[0].len(), MAX_FILE_POINTS + 1);
}

#[test]
fn only_an_id_of_our_own_namespace_is_taken_and_a_refusal_says_why() {
    // SPEC-0103, criteria 19 and 20.
    let id = "1".repeat(32);
    let body = |namespace: &str| {
        format!(
            r#"<trk><extensions><o:id xmlns:o="{namespace}">{id}</o:id></extensions><trkseg><trkpt lat="1" lon="2"/></trkseg></trk>"#
        )
    };
    let own = read_body(&body(NAMESPACE));
    assert_eq!(own.tracks[0].id, Id::parse(&id));
    let other = read_body(&body("urn:other"));
    assert_eq!(other.tracks[0].id, None);
    assert_eq!(
        Refused::TooManyTracks.to_string(),
        "the file holds more than 1000 tracks"
    );
}

#[test]
fn a_routes_profile_comes_back_from_a_file_that_is_written() {
    // SPEC-0103, criterion 21.
    let file = read_body(r#"<rte><name>r</name><rtept lat="1" lon="2"/></rte>"#);
    let mut routes = file.routes.clone();
    assert_eq!(routes[0].data.profile, None);
    routes[0].data.profile = Some("cruise-2".to_owned());
    let again = read(write(&[], &routes).as_bytes()).expect("read");
    assert_eq!(again.routes, routes);
    routes[0].data.profile = Some("no such thing".to_owned());
    let refused = read(write(&[], &routes).as_bytes()).expect("read");
    assert_eq!((refused.routes.len(), refused.skipped.len()), (0, 1));
}

#[test]
fn a_profile_is_taken_only_from_our_own_namespace_and_from_the_route_itself() {
    // SPEC-0103, criterion 21.
    let body = |namespace: &str, of_route: &str, of_point: &str| {
        format!(r#"<rte><name>r</name>{of_route}<rtept lat="1" lon="2">{of_point}</rtept></rte>"#)
            .replace("NS", namespace)
    };
    let element = r#"<extensions><o:profile xmlns:o="NS">cruise</o:profile></extensions>"#;
    let profile = |body: String| read_body(&body).routes[0].data.profile.clone();
    assert_eq!(
        profile(body(NAMESPACE, element, "")).as_deref(),
        Some("cruise")
    );
    assert_eq!(profile(body("urn:other", element, "")), None);
    assert_eq!(profile(body(NAMESPACE, "", element)), None);
}
