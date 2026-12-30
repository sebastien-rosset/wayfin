//! The routes that other devices send (SPEC-0069): their points are named in one sentence and placed
//! in others.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use engine_api::{Monotonic, ReceivedPoint, ReceivedRoute, RouteReport, SourceId};
use geodesy::Position;

use crate::store::SnapshotCell;

/// The most routes kept, over every sender; the one heard longest ago makes room.
pub const MAX_ROUTES: usize = 32;

/// The most waypoint positions kept, over every sender; the one heard longest ago makes room.
pub const MAX_WAYPOINTS: usize = 1024;

/// A position said longer than this before or after its route was heard is not taken for one of the
/// route's: a sender may give the name to another place.
pub const TOGETHER: Duration = Duration::from_secs(10 * 60);

/// A route not heard for this long is no longer said to be the one followed.
pub const FOLLOWED_FOR: Duration = Duration::from_secs(10 * 60);

/// Where readers load the received routes.
pub type ReceivedRoutesCell = SnapshotCell<Vec<ReceivedRoute>>;

#[derive(Debug)]
struct Heard {
    active: bool,
    points: Vec<String>,
    at: Monotonic,
}

/// What has been heard of routes.
#[derive(Debug)]
pub struct ReceivedRoutes {
    waypoints: BTreeMap<(SourceId, String), (Position, Monotonic)>,
    routes: BTreeMap<(SourceId, Option<String>), Heard>,
    cell: ReceivedRoutesCell,
    dirty: bool,
}

impl Default for ReceivedRoutes {
    fn default() -> Self {
        Self {
            waypoints: BTreeMap::new(),
            routes: BTreeMap::new(),
            cell: SnapshotCell::new(Arc::default()),
            dirty: false,
        }
    }
}

/// Makes room for a new key in a map that holds at most `limit`.
fn room<K: Ord + Clone, V>(
    map: &mut BTreeMap<K, V>,
    key: &K,
    limit: usize,
    at: impl Fn(&V) -> Monotonic,
) {
    if map.len() < limit || map.contains_key(key) {
        return;
    }
    let oldest = map
        .iter()
        .min_by_key(|(_, v)| at(v))
        .map(|(k, _)| k.clone());
    if let Some(oldest) = oldest {
        map.remove(&oldest);
    }
}

impl ReceivedRoutes {
    /// Where readers load them.
    pub fn cell(&self) -> ReceivedRoutesCell {
        self.cell.clone()
    }

    /// Takes what a sender says.
    pub fn take(&mut self, sender: &SourceId, report: RouteReport, at: Monotonic) {
        match report {
            RouteReport::Waypoint { name, position } => {
                let key = (sender.clone(), name);
                room(&mut self.waypoints, &key, MAX_WAYPOINTS, |v| v.1);
                self.waypoints.insert(key, (position, at));
            }
            RouteReport::Route {
                name,
                active,
                points,
            } => {
                if points.is_empty() {
                    self.none(sender, name, active);
                } else {
                    let key = (sender.clone(), name);
                    if active {
                        self.follows_no_other(&key);
                    }
                    room(&mut self.routes, &key, MAX_ROUTES, |v| v.at);
                    self.routes.insert(key, Heard { active, points, at });
                }
            }
        }
        self.dirty = true;
    }

    /// A sender follows one route: the one said to be followed before, in the same form (named, or
    /// the list of R00, which has no name), is not any longer.
    fn follows_no_other(&mut self, (sender, name): &(SourceId, Option<String>)) {
        for ((from, other), heard) in &mut self.routes {
            if from == sender && other != name && other.is_some() == name.is_some() {
                heard.active = false;
            }
        }
    }

    /// A sender says that a route has no points, or that it follows none.
    fn none(&mut self, sender: &SourceId, name: Option<String>, active: bool) {
        self.routes.remove(&(sender.clone(), name));
        if active {
            for ((from, _), heard) in &mut self.routes {
                heard.active &= from != sender;
            }
        }
    }

    /// Forgets what came from sources whose names start with one of these.
    pub fn withdraw(&mut self, prefixes: &[String]) {
        let gone = |source: &SourceId| {
            prefixes
                .iter()
                .any(|p| source.as_str().starts_with(p.as_str()))
        };
        let before = (self.waypoints.len(), self.routes.len());
        self.waypoints.retain(|(source, _), _| !gone(source));
        self.routes.retain(|(source, _), _| !gone(source));
        self.dirty |= before != (self.waypoints.len(), self.routes.len());
    }

    /// Publishes what has changed by `now`.
    pub fn publish(&mut self, now: Monotonic) {
        for heard in self.routes.values_mut() {
            if heard.active && now.since(heard.at) > FOLLOWED_FOR {
                heard.active = false;
                self.dirty = true;
            }
        }
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let routes = self
            .routes
            .iter()
            .map(|((sender, name), heard)| {
                let points = heard
                    .points
                    .iter()
                    .map(|point| {
                        let placed = self.waypoints.get(&(sender.clone(), point.clone()));
                        let position = placed
                            .filter(|(_, when)| {
                                heard.at.since(*when).max(when.since(heard.at)) <= TOGETHER
                            })
                            .map(|&(position, _)| position);
                        ReceivedPoint {
                            name: point.clone(),
                            position,
                        }
                    })
                    .collect();
                ReceivedRoute {
                    source: sender.clone(),
                    name: name.clone(),
                    active: heard.active,
                    points,
                    heard: heard.at,
                }
            })
            .collect();
        self.cell.store(Arc::new(routes));
    }
}

#[cfg(test)]
mod tests;
