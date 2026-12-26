//! The typed value of the route and waypoint list (SPEC-0044).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a route does not follow it: nothing here sends a route or reaches an autopilot.

use super::messages::{Message, Named, NavigationRouteWpInformationItem};
use super::satellites::non_empty;
use super::{Typed, position_in_range, small};
use geodesy::Position;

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

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

fn waypoint(sent: &NavigationRouteWpInformationItem) -> RouteWaypoint {
    RouteWaypoint {
        id: small(sent.wp_id),
        name: non_empty(sent.wp_name.as_ref()),
        position: sent
            .wp_latitude
            .zip(sent.wp_longitude)
            .and_then(|(latitude, longitude)| position_in_range(latitude, longitude)),
    }
}

/// The typed value of a route message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::NavigationRouteWpInformation(m) => Typed::RouteInformation(RouteInformation {
            start_rps: small(m.start_rps),
            item_count: small(m.nitems),
            database_id: small(m.database_id),
            route_id: small(m.route_id),
            direction: lookup(m.navigation_direction_in_route, RouteDirection::from_code),
            supplementary_data: m.supplementary_route_wp_data_available,
            name: non_empty(m.route_name.as_ref()),
            waypoints: m.items.iter().map(waypoint).collect(),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
