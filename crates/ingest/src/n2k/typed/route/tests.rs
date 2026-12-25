//! Tests for SPEC-0044. Payloads are built from the vendored layout (`pgn::definitions`) and the string
//! framing of SPEC-0042, never from a second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, set, unknown};
use crate::n2k::typed::{Typed, typed};

const ROUTE: u32 = 129285;

fn route(p: &[u8]) -> RouteInformation {
    match typed(ROUTE, p) {
        Some(Typed::RouteInformation(v)) => v,
        other => panic!("expected 129285, got {other:?}"),
    }
}

/// A `STRING_LAU` of one-byte characters (SPEC-0042).
fn lau(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 2) as u8, 1];
    v.extend_from_slice(text);
    v
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// A waypoint as sent: its number, its name, its latitude and its longitude in degrees.
type Sent<'a> = (u16, &'a [u8], f64, f64);

fn coordinate(degrees: f64) -> [u8; 4] {
    ((degrees / 1e-7).round() as i32).to_le_bytes()
}

/// A route message: the nine bytes of fixed fields, the name, the reserved byte and the waypoints.
fn payload(count: u64, name: &[u8], waypoints: &[Sent<'_>]) -> Vec<u8> {
    let mut p = blank(9);
    set(&mut p, ROUTE, "startRps", 4.0);
    code(&mut p, ROUTE, "nitems", count);
    set(&mut p, ROUTE, "databaseId", 5.0);
    set(&mut p, ROUTE, "routeId", 6.0);
    code(&mut p, ROUTE, "navigationDirectionInRoute", 1);
    code(&mut p, ROUTE, "supplementaryRouteWpDataAvailable", 1);
    // The name starts right after the fixed fields: check it against the layout.
    assert_eq!(usize::from(info(ROUTE, "routeName").bit_offset), 72);
    p.extend(lau(name));
    p.push(0xFF);
    for (id, name, lat, lon) in waypoints {
        p.extend(id.to_le_bytes());
        p.extend(lau(name));
        p.extend(coordinate(*lat));
        p.extend(coordinate(*lon));
    }
    p
}

const TWO: [Sent<'static>; 2] = [(1, b"Alpha", 37.5, -122.25), (2, b"Bravo", 38.0, -123.0)];

fn degrees(p: Option<Position>) -> Option<(f64, f64)> {
    p.map(|p| (p.latitude_degrees(), p.longitude_degrees()))
}

fn close(a: Option<(f64, f64)>, b: (f64, f64)) -> bool {
    a.is_some_and(|a| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9)
}

// ---- the lookup

#[test]
fn the_two_directions_have_names_and_no_other_code_has() {
    assert_eq!(RouteDirection::from_code(0), Some(RouteDirection::Forward));
    assert_eq!(RouteDirection::from_code(1), Some(RouteDirection::Reverse));
    for code in 2..=300u64 {
        assert_eq!(RouteDirection::from_code(code), None, "{code}");
    }
}

// ---- the route

#[test]
fn a_route_has_every_field_and_its_waypoints_in_order() {
    let r = route(&payload(2, b"Home to Bay", &TWO));
    assert_eq!(r.start_rps, Some(4));
    assert_eq!(r.item_count, Some(2));
    assert_eq!(r.database_id, Some(5));
    assert_eq!(r.route_id, Some(6));
    assert_eq!(r.direction, Some(RouteDirection::Reverse));
    assert_eq!(r.supplementary_data, Some(true));
    assert_eq!(r.name, some("Home to Bay"));
    assert_eq!(r.waypoints.len(), 2);
    assert_eq!(r.waypoints[0].id, Some(1));
    assert_eq!(r.waypoints[0].name, some("Alpha"));
    assert!(close(degrees(r.waypoints[0].position), (37.5, -122.25)));
    assert_eq!(r.waypoints[1].id, Some(2));
    assert_eq!(r.waypoints[1].name, some("Bravo"));
    assert!(close(degrees(r.waypoints[1].position), (38.0, -123.0)));
}

#[test]
fn the_direction_and_the_supplementary_flag_follow_their_tables() {
    for (raw, expected) in [
        (0, Some(RouteDirection::Forward)),
        (1, Some(RouteDirection::Reverse)),
        (2, None),
        (6, None),
        (7, None),
    ] {
        let mut p = payload(0, b"R", &[]);
        code(&mut p, ROUTE, "navigationDirectionInRoute", raw);
        assert_eq!(route(&p).direction, expected, "direction {raw}");
    }
    for (raw, expected) in [(0, Some(false)), (1, Some(true)), (2, None), (3, None)] {
        let mut p = payload(0, b"R", &[]);
        code(&mut p, ROUTE, "supplementaryRouteWpDataAvailable", raw);
        assert_eq!(route(&p).supplementary_data, expected, "flag {raw}");
    }
}

#[test]
fn unknown_numbers_are_absent_and_zero_is_a_number() {
    let mut p = payload(0, b"R", &[]);
    for id in ["startRps", "nitems", "databaseId", "routeId"] {
        unknown(&mut p, ROUTE, id);
    }
    let r = route(&p);
    assert_eq!(r.start_rps, None);
    assert_eq!(r.item_count, None);
    assert_eq!(r.database_id, None);
    assert_eq!(r.route_id, None);
    for id in ["startRps", "nitems", "databaseId", "routeId"] {
        code(&mut p, ROUTE, id, 0);
    }
    let r = route(&p);
    assert_eq!(r.start_rps, Some(0));
    assert_eq!(r.item_count, Some(0));
    assert_eq!(r.database_id, Some(0));
    assert_eq!(r.route_id, Some(0));
}

#[test]
fn an_empty_route_name_is_absent_and_the_waypoints_are_still_read() {
    let r = route(&payload(2, b"", &TWO));
    assert_eq!(r.name, None);
    assert_eq!(r.waypoints.len(), 2);
}

// ---- the waypoints

#[test]
fn a_waypoint_with_an_unknown_position_stays_in_the_list() {
    let mut p = payload(2, b"R", &TWO);
    // The first waypoint's latitude: after the name's 2+1 bytes, the reserved byte and the id and name.
    let at = 9 + 3 + 1 + 2 + 7;
    p[at..at + 4].copy_from_slice(&i32::MAX.to_le_bytes());
    let r = route(&p);
    assert_eq!(r.waypoints.len(), 2);
    assert_eq!(r.waypoints[0].id, Some(1));
    assert_eq!(r.waypoints[0].name, some("Alpha"));
    assert_eq!(r.waypoints[0].position, None);
    assert!(close(degrees(r.waypoints[1].position), (38.0, -123.0)));
    // The same with the longitude.
    let mut p = payload(2, b"R", &TWO);
    p[at + 4..at + 8].copy_from_slice(&i32::MAX.to_le_bytes());
    let r = route(&p);
    assert_eq!(r.waypoints[0].position, None);
    assert!(r.waypoints[1].position.is_some());
}

#[test]
fn positions_are_in_range_at_the_edges_and_absent_beyond_them() {
    let edges: [Sent<'_>; 4] = [
        (1, b"a", 90.0, 180.0),
        (2, b"b", -90.0, -180.0),
        (3, b"c", 90.1, 0.0),
        (4, b"d", 0.0, 180.1),
    ];
    let r = route(&payload(4, b"R", &edges));
    assert!(close(degrees(r.waypoints[0].position), (90.0, 180.0)));
    // The longitude -180 is the same meridian as 180 and the position type may say either.
    let low = degrees(r.waypoints[1].position).expect("the edge is a position");
    assert!((low.0 + 90.0).abs() < 1e-9 && (low.1.abs() - 180.0).abs() < 1e-9);
    assert_eq!(r.waypoints[2].position, None);
    assert_eq!(r.waypoints[3].position, None);
    // Zero is a position.
    let r = route(&payload(1, b"R", &[(0, b"z", 0.0, 0.0)]));
    assert!(close(degrees(r.waypoints[0].position), (0.0, 0.0)));
    assert_eq!(r.waypoints[0].id, Some(0));
}

#[test]
fn a_waypoint_number_that_is_unknown_and_an_empty_name_are_absent() {
    let mut p = payload(1, b"R", &[(1, b"", 1.0, 2.0)]);
    let at = 9 + 3 + 1;
    p[at..at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    let w = &route(&p).waypoints[0];
    assert_eq!(w.id, None);
    assert_eq!(w.name, None);
    assert!(w.position.is_some());
}

#[test]
fn the_count_the_payload_and_the_cap_bound_the_waypoints() {
    let count = |p: &[u8]| route(p).waypoints.len();
    // The count says more than the payload holds, as much, less, and none.
    assert_eq!(count(&payload(5, b"R", &TWO)), 2);
    assert_eq!(count(&payload(2, b"R", &TWO)), 2);
    assert_eq!(count(&payload(1, b"R", &TWO)), 1);
    assert_eq!(count(&payload(0, b"R", &TWO)), 0);
    // An unknown count means as many as the payload holds.
    assert_eq!(count(&payload(65535, b"R", &TWO)), 2);
    // The cap.
    let one: Sent<'_> = (1, b"", 1.0, 1.0);
    let many = vec![one; 300];
    assert_eq!(count(&payload(65535, b"R", &many)), 255);
    assert_eq!(count(&payload(300, b"R", &many)), 255);
    assert_eq!(count(&payload(255, b"R", &many)), 255);
    assert_eq!(count(&payload(254, b"R", &many)), 254);
}

#[test]
fn a_cut_payload_loses_what_is_cut_and_keeps_the_rest() {
    let full = payload(2, b"Route", &TWO);
    let first_end = payload(2, b"Route", &TWO[..1]).len();
    for end in 0..=full.len() {
        let r = route(&full[..end]);
        let expected = if end >= full.len() {
            2
        } else if end >= first_end {
            1
        } else {
            0
        };
        assert_eq!(r.waypoints.len(), expected, "{end}");
        // The name is whole from the end of its text; before that it is absent.
        assert_eq!(r.name.is_some(), end >= 9 + 7, "{end}");
    }
    // The numbers before the name stay when the name is cut.
    let r = route(&full[..12]);
    assert_eq!(r.route_id, Some(6));
    assert_eq!(r.name, None);
    assert_eq!(route(&[]).start_rps, None);
}

#[test]
fn a_route_name_with_an_unknown_control_byte_is_absent_and_the_waypoints_are_read() {
    let mut p = payload(2, b"Route", &TWO);
    p[10] = 2;
    let r = route(&p);
    assert_eq!(r.name, None);
    assert_eq!(r.waypoints.len(), 2);
}

// ---- the dispatch and safety

#[test]
fn the_number_gives_its_variant_and_the_route_service_numbers_are_not_typed() {
    assert!(matches!(
        typed(ROUTE, &[]),
        Some(Typed::RouteInformation(_))
    ));
    for pgn in [130064, 130065, 130066, 130067, 130068, 130069, 130070] {
        assert_eq!(hand_written(pgn, &[0; 40]), None, "{pgn}");
    }
}

#[test]
fn nothing_panics_on_any_length_or_fill() {
    for len in 0..120 {
        for fill in [0x00u8, 0x01, 0x02, 0x55, 0xFF] {
            let _ = typed(ROUTE, &vec![fill; len]);
        }
    }
}
