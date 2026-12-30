//! SPEC-0069, criteria 16 to 19: routes that another device sends.

use engine_api::ReceivedRoute;

use super::*;

fn waypoint(name: &str, latitude: &str) -> Vec<u8> {
    sentence(&format!("GPWPL,{latitude},N,00400.000,W,{name}"))
}

fn heard(p: &mut Pipeline, millis: u64, lines: Vec<Vec<u8>>) -> Vec<ReceivedRoute> {
    for bytes in lines {
        line(p, 0, millis, bytes);
    }
    p.tick(ms(millis));
    p.received_routes().load().to_vec()
}

#[test]
fn a_route_of_several_sentences_is_whole_once_every_point_is_placed() {
    let mut p = pipeline(&["plotter"]);
    let routes = heard(
        &mut p,
        1000,
        vec![
            waypoint("A", "4800.000"),
            sentence("GPRTE,2,1,c,HOME,A"),
            sentence("GPRTE,2,2,c,HOME,B"),
        ],
    );
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].name.as_deref(), Some("HOME"));
    assert!(!routes[0].active);
    // A point with no position: not offered as complete.
    assert_eq!(routes[0].route(), None);
    let routes = heard(&mut p, 2000, vec![waypoint("B", "4806.000")]);
    let route = routes[0].route().expect("whole");
    assert_eq!(route.name, "HOME");
    let names: Vec<&str> = route.points.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert!((route.points[1].position.latitude_degrees() - 48.1).abs() < 1e-9);
}

#[test]
fn a_position_said_long_before_the_route_is_not_taken_for_it() {
    let mut p = pipeline(&["plotter"]);
    heard(&mut p, 1000, vec![waypoint("A", "4800.000")]);
    let routes = heard(&mut p, 700_000, vec![sentence("GPRTE,1,1,c,OLD,A")]);
    assert_eq!(routes[0].route(), None);
}

#[test]
fn the_followed_route_is_marked_and_changes_nothing_by_itself() {
    let mut p = pipeline(&["plotter"]);
    let routes = heard(
        &mut p,
        1000,
        vec![
            waypoint("A", "4800.000"),
            sentence("GPRTE,1,1,w,GO,A"),
            sentence("GPR00,A"),
        ],
    );
    assert_eq!(routes.len(), 2);
    assert!(routes.iter().all(|r| r.active && r.route().is_some()));
    assert!(p.alerts().load().is_empty());
    assert_eq!(p.course(), (None, None));
}

#[test]
fn a_connection_that_goes_takes_its_routes_with_it() {
    let mut p = pipeline(&["plotter"]);
    heard(&mut p, 1000, vec![sentence("GPRTE,1,1,c,GO,A")]);
    p.remove(0);
    p.tick(ms(2000));
    assert!(p.received_routes().load().is_empty());
}
