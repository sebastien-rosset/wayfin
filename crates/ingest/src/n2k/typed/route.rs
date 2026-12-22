//! The typed value of the route and waypoint list (SPEC-0044).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a route does not follow it: nothing here sends a route or reaches an autopilot.

use geodesy::Position;

use super::Decoded;

/// The direction a route is followed in (the database's `DIRECTION`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteDirection {
    /// 0: forward.
    Forward,
    /// 1: reverse.
    Reverse,
}

impl RouteDirection {
    /// The direction of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(_code: u64) -> Option<Self> {
        None
    }
}

/// One waypoint of a route.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteWaypoint {
    /// The waypoint's number, as sent.
    pub id: Option<u16>,
    /// The waypoint's name.
    pub name: Option<String>,
    /// Where it is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
}

/// PGN 129285: a route and its waypoints.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteInformation {
    /// The database's "Start RPS#", as sent (Decision 1).
    pub start_rps: Option<u16>,
    /// The database's "nItems", as sent: how many waypoints the message says it carries.
    pub item_count: Option<u16>,
    /// The database the route is in, as sent.
    pub database_id: Option<u16>,
    /// The route's number, as sent.
    pub route_id: Option<u16>,
    /// The direction the route is followed in.
    pub direction: Option<RouteDirection>,
    /// Whether the sender has more data about each waypoint than this message carries.
    pub supplementary_data: Option<bool>,
    /// The route's name.
    pub name: Option<String>,
    /// The waypoints that the payload holds, in the order sent.
    pub waypoints: Vec<RouteWaypoint>,
}

pub(super) fn route_information(_d: &Decoded<'_>) -> RouteInformation {
    RouteInformation {
        start_rps: None,
        item_count: None,
        database_id: None,
        route_id: None,
        direction: None,
        supplementary_data: None,
        name: None,
        waypoints: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
