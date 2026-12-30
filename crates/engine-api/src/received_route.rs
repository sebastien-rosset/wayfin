//! Routes that another device sends (SPEC-0069): a plan it has, which the user may take into the
//! route library. They never change the active course.

use geodesy::Position;

use crate::{Leg, Monotonic, Route, RoutePoint, SourceId};

/// What a sender says of its routes, one sentence or one whole route at a time.
#[derive(Debug, Clone, PartialEq)]
pub enum RouteReport {
    /// Where the waypoint of this name is.
    Waypoint {
        /// Its name.
        name: String,
        /// Its position.
        position: Position,
    },
    /// The names of the points of a route, in order.
    Route {
        /// The route's identifier, when it has one.
        name: Option<String>,
        /// Whether it is the route the sender is following.
        active: bool,
        /// The names of its waypoints.
        points: Vec<String>,
    },
}

/// A point of a received route.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedPoint {
    /// The name the route calls it.
    pub name: String,
    /// Where it is, when the sender has said it lately.
    pub position: Option<Position>,
}

/// A route that a sender has.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedRoute {
    /// The sender: a connection and a talker.
    pub source: SourceId,
    /// The route's identifier, when it has one.
    pub name: Option<String>,
    /// Whether it is the route the sender is following.
    pub active: bool,
    /// Its points, in order.
    pub points: Vec<ReceivedPoint>,
    /// When it was last heard.
    pub heard: Monotonic,
}

impl ReceivedRoute {
    /// The route as the library takes it, for a client to create when the user accepts it. `None`
    /// while the position of any point is missing: a route with a hole is another route.
    #[must_use]
    pub fn route(&self) -> Option<Route> {
        let points: Vec<RoutePoint> = self
            .points
            .iter()
            .map(|point| {
                Some(RoutePoint {
                    extras: Default::default(),
                    position: point.position?,
                    name: point.name.clone(),
                    waypoint: None,
                    leg: Leg::default(),
                    margins: None,
                })
            })
            .collect::<Option<_>>()?;
        (!points.is_empty()).then(|| Route {
            profile: None,
            extras: Default::default(),
            name: self
                .name
                .clone()
                .unwrap_or_else(|| "Received route".to_owned()),
            note: String::new(),
            points,
        })
    }
}

#[cfg(test)]
mod tests;
