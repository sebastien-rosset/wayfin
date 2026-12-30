//! SPEC-0069, criteria 16 and 17: the route that a received one is offered as.

use geodesy::Position;

use super::*;
use crate::{Monotonic, SourceId};

fn received(points: &[&str]) -> ReceivedRoute {
    let at = Position::from_degrees(48.0, -4.0).expect("a position");
    ReceivedRoute {
        source: SourceId::new("a"),
        name: None,
        active: true,
        points: points
            .iter()
            .map(|&name| ReceivedPoint {
                name: name.to_owned(),
                position: Some(at),
            })
            .collect(),
        heard: Monotonic::from_secs(1),
    }
}

#[test]
fn a_list_of_points_is_offered_and_a_route_of_none_is_not() {
    let route = received(&["X"]).route().expect("a route");
    assert_eq!(route.name, "Received route");
    assert_eq!(route.points.len(), 1);
    assert_eq!(received(&[]).route(), None);
}
