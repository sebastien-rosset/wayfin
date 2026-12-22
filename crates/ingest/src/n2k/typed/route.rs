//! The typed value of the route and waypoint list (SPEC-0044).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a route does not follow it: nothing here sends a route or reaches an autopilot.

use geodesy::Position;

use super::gnss::{at, lookup};
use super::network::whole;
use super::satellites::text;
use super::steering::yes_no;
use super::{Decoded, Value, position_in_range};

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
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Forward,
            1 => Self::Reverse,
            _ => return None,
        })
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

pub(super) fn route_information(d: &Decoded<'_>) -> RouteInformation {
    let waypoints = d.fields.iter().filter(|f| f.info.id == "wpId").count();
    RouteInformation {
        start_rps: whole(d, "startRps"),
        item_count: whole(d, "nitems"),
        database_id: whole(d, "databaseId"),
        route_id: whole(d, "routeId"),
        direction: lookup(d, "navigationDirectionInRoute", RouteDirection::from_code),
        supplementary_data: yes_no(d, "supplementaryRouteWpDataAvailable"),
        name: text(d, "routeName"),
        waypoints: (0..waypoints).map(|n| waypoint(d, n)).collect(),
    }
}

/// The waypoint of one repetition of the set.
fn waypoint(d: &Decoded<'_>, n: usize) -> RouteWaypoint {
    let number = |id: &str| match at(d, id, n) {
        Some(Value::Number(v)) => Some(*v),
        _ => None,
    };
    let position = match (number("wpLatitude"), number("wpLongitude")) {
        (Some(latitude), Some(longitude)) => position_in_range(latitude, longitude),
        _ => None,
    };
    RouteWaypoint {
        id: number("wpId").and_then(|id| u16::try_from(id as u64).ok()),
        name: match at(d, "wpName", n) {
            Some(Value::Text(name)) if !name.is_empty() => Some(name.clone()),
            _ => None,
        },
        position,
    }
}

#[cfg(test)]
mod tests;
