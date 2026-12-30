//! SPEC-0069, criteria 16 to 20: what is kept of the routes that other devices send.

use engine_api::{RouteReport, SourceId};
use geodesy::Position;

use super::*;

fn source(name: &str) -> SourceId {
    SourceId::new(name)
}

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn route(name: Option<&str>, active: bool, points: &[&str]) -> RouteReport {
    RouteReport::Route {
        name: name.map(str::to_owned),
        active,
        points: points.iter().map(|&p| p.to_owned()).collect(),
    }
}

fn waypoint(name: &str) -> RouteReport {
    RouteReport::Waypoint {
        name: name.to_owned(),
        position: Position::from_degrees(48.0, -4.0).expect("a position"),
    }
}

fn published(routes: &mut ReceivedRoutes, at: u64) -> Vec<ReceivedRoute> {
    routes.publish(secs(at));
    routes.cell().load().to_vec()
}

/// The sender and name of every route that is followed.
fn followed(routes: &[ReceivedRoute]) -> Vec<(String, Option<String>)> {
    let on = routes.iter().filter(|r| r.active);
    on.map(|r| (r.source.as_str().to_owned(), r.name.clone()))
        .collect()
}

fn named(sender: &str, name: &str) -> (String, Option<String>) {
    (sender.to_owned(), Some(name.to_owned()))
}

// SPEC-0069, criterion 20: one per sender and form, and no other sender's.
#[test]
fn following_a_route_ends_only_the_senders_own_of_the_same_form() {
    let (a, b) = (source("a"), source("b"));
    let mut routes = ReceivedRoutes::default();
    routes.take(&a, route(Some("1"), true, &["X"]), secs(1));
    routes.take(&a, route(None, true, &["X"]), secs(1));
    routes.take(&b, route(Some("1"), true, &["X"]), secs(1));
    routes.take(&b, route(Some("2"), false, &["X"]), secs(1));
    assert_eq!(
        followed(&published(&mut routes, 2)),
        [("a".to_owned(), None), named("a", "1"), named("b", "1")]
    );
    routes.take(&a, route(Some("2"), true, &["X"]), secs(3));
    assert_eq!(
        followed(&published(&mut routes, 4)),
        [("a".to_owned(), None), named("a", "2"), named("b", "1")]
    );
}

// SPEC-0069, criterion 20: an empty list ends only what its sender followed.
#[test]
fn an_empty_list_ends_only_the_senders_own() {
    let (a, b) = (source("a"), source("b"));
    let mut routes = ReceivedRoutes::default();
    routes.take(&a, route(Some("1"), true, &["X"]), secs(1));
    routes.take(&b, route(Some("1"), true, &["X"]), secs(1));
    routes.take(&a, route(Some("gone"), false, &[]), secs(2));
    assert_eq!(
        followed(&published(&mut routes, 2)),
        [named("a", "1"), named("b", "1")]
    );
    routes.take(&a, route(None, true, &[]), secs(3));
    assert_eq!(followed(&published(&mut routes, 3)), [named("b", "1")]);
}

// SPEC-0069, criterion 20: a followed route is said again within 10 minutes.
#[test]
fn a_route_is_followed_for_ten_minutes_after_it_is_heard() {
    let mut routes = ReceivedRoutes::default();
    routes.take(&source("a"), route(Some("1"), true, &["X"]), secs(1));
    assert_eq!(followed(&published(&mut routes, 601)).len(), 1);
    assert_eq!(followed(&published(&mut routes, 602)), []);
}

// SPEC-0069, criterion 17: a position said within 10 minutes of the route.
#[test]
fn a_position_counts_for_ten_minutes_either_side_of_its_route() {
    for (said, heard, placed) in [(0, 600, true), (0, 601, false), (601, 1, true)] {
        let mut routes = ReceivedRoutes::default();
        let a = source("a");
        routes.take(&a, waypoint("X"), secs(said));
        routes.take(&a, route(Some("1"), false, &["X"]), secs(heard));
        let points = &published(&mut routes, 700)[0].points;
        assert_eq!(points[0].position.is_some(), placed, "{said} {heard}");
    }
}

// SPEC-0069, criterion 19.
#[test]
fn what_a_gone_connection_sent_goes_and_is_published() {
    let mut routes = ReceivedRoutes::default();
    let (a, b) = (source("a/GP"), source("b/GP"));
    routes.take(&a, route(Some("1"), false, &["X"]), secs(1));
    routes.take(&b, route(Some("1"), false, &["X"]), secs(1));
    routes.take(&b, waypoint("X"), secs(1));
    assert_eq!(published(&mut routes, 2).len(), 2);
    routes.withdraw(&["a/".to_owned()]);
    let left = published(&mut routes, 3);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].source, b);
    assert!(left[0].points[0].position.is_some());
    // Positions alone, with no route: nothing is left of them.
    routes.take(&a, waypoint("Y"), secs(4));
    published(&mut routes, 4);
    routes.withdraw(&["a/".to_owned()]);
    routes.take(&a, route(Some("2"), false, &["Y"]), secs(5));
    let back = published(&mut routes, 5);
    assert_eq!(back[0].points[0].position, None);
}

// SPEC-0069, criterion 16: what is kept is bounded, and what was heard longest ago makes room.
#[test]
fn the_route_heard_longest_ago_makes_room() {
    let a = source("a");
    let mut routes = ReceivedRoutes::default();
    let name = |i: usize| format!("{i:03}");
    for i in 0..MAX_ROUTES {
        routes.take(&a, route(Some(&name(i)), false, &["X"]), secs(i as u64 + 1));
    }
    let count = |routes: &mut ReceivedRoutes, wanted: &str, at: u64| {
        let all = published(routes, at);
        let has = all.iter().any(|r| r.name.as_deref() == Some(wanted));
        (all.len(), has)
    };
    // Said again: nothing makes room.
    routes.take(&a, route(Some(&name(5)), false, &["X"]), secs(100));
    assert_eq!(count(&mut routes, "000", 101), (MAX_ROUTES, true));
    routes.take(&a, route(Some("new"), false, &["X"]), secs(102));
    assert_eq!(count(&mut routes, "000", 103), (MAX_ROUTES, false));
    assert_eq!(count(&mut routes, "001", 104), (MAX_ROUTES, true));
}
