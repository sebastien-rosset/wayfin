//! What a NMEA 2000 connection has to remember to complete a course (SPEC-0085 criteria 8 and 9): the
//! names of the waypoints that each device listed, and the time the satellites gave.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use engine_api::CourseSays;
use engine_api::Monotonic;
use geodesy::{Position, geodesic};

use crate::n2k::typed::{NavigationData, Typed};

/// The most waypoint names kept for one device.
const NAMES_PER_DEVICE: usize = 2048;
/// How far the listed place of a waypoint may be from the place a course gives it, metres, and still be
/// the same waypoint.
const SAME_PLACE: f64 = 100.0;
/// How long the time of a fix stands for the time now.
const TIME_FOR: Duration = Duration::from_secs(5);

/// What is remembered of the devices `D` of one connection.
#[derive(Debug)]
pub(crate) struct Memory<D> {
    names: BTreeMap<D, BTreeMap<u16, (Arc<str>, Position)>>,
    /// Seconds since 1970 of the last live fix, and when it was received.
    utc: Option<(f64, Monotonic)>,
}

impl<D> Default for Memory<D> {
    fn default() -> Self {
        Self {
            names: BTreeMap::new(),
            utc: None,
        }
    }
}

impl<D: Ord + Copy> Memory<D> {
    /// Takes note of the waypoints a device lists.
    pub(crate) fn list(&mut self, device: D, message: &Typed) {
        let Typed::RouteInformation(route) = message else {
            return;
        };
        let names = self.names.entry(device).or_default();
        for waypoint in &route.waypoints {
            let (Some(id), Some(position)) = (waypoint.id, waypoint.position) else {
                continue;
            };
            let name = waypoint.name.as_deref().map_or("", str::trim);
            if name.is_empty() {
                names.remove(&id);
            } else if names.len() < NAMES_PER_DEVICE || names.contains_key(&id) {
                names.insert(id, (name.into(), position));
            }
        }
    }

    /// Takes note of the time of a fix that is live.
    pub(crate) fn fix(&mut self, utc: Option<f64>, at: Monotonic) {
        if let Some(utc) = utc {
            self.utc = Some((utc, at));
        }
    }

    /// Forgets the names a device listed: the address or NAME is no longer that device's.
    pub(crate) fn forget(&mut self, device: D) {
        self.names.remove(&device);
    }

    /// Gives what a 129284 says its destination's name and time to go, when they are known.
    pub(crate) fn complete(
        &self,
        device: D,
        d: &NavigationData,
        at: Monotonic,
        says: &mut CourseSays,
    ) {
        if let Some(name) = self.name(device, d) {
            says.names_destination = true;
            says.destination = Some(name);
        }
        says.time_to_go = self.time_to_go(d, at).map(|seconds| (2, seconds));
    }

    fn name(&self, device: D, d: &NavigationData) -> Option<Arc<str>> {
        let id = u16::try_from(d.destination_waypoint?).ok()?;
        let (name, listed) = self.names.get(&device)?.get(&id)?;
        let apart = geodesic::inverse(*listed, d.destination?).distance.metres();
        (apart <= SAME_PLACE).then(|| Arc::clone(name))
    }

    fn time_to_go(&self, d: &NavigationData, at: Monotonic) -> Option<f64> {
        let arrival = d.eta.unix_seconds()?;
        let (fix, received) = self.utc?;
        let since = at.since(received);
        if since > TIME_FOR {
            return None;
        }
        let left = arrival - fix - since.as_secs_f64();
        (left > 0.0).then_some(left)
    }
}
