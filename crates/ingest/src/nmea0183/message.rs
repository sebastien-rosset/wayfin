//! Whole messages built from the sentences of a group: GSV satellites and RTE routes.
//!
//! Spec: `specs/0016-nmea0183-gsv-and-routes.md`. Pure: time is an argument, nothing is read or
//! written, nothing panics. Each assembler wraps the `assemble::Assembler` of SPEC-0014; use one per
//! input (SPEC-0014, Decision 1).

use std::time::Duration;

use super::assemble::{Assembler, Counters, GroupKey, Limits, Reject};
use super::parse::{Gsv, RouteMode, Rte, SatelliteInView, Talker, WaypointId};

/// What a push to a typed assembler did.
#[derive(Debug, Clone, PartialEq)]
pub enum Assembled<T> {
    /// The message is complete.
    Complete(T),
    /// The sentence was kept; more are expected.
    Pending,
    /// The sentence was not accepted (SPEC-0014 criteria 19 and 20).
    Rejected(Reject),
    /// The sentences of the group disagree with each other; the group is gone.
    Inconsistent,
}

/// All the satellites of one GSV group.
#[derive(Debug, Clone, PartialEq)]
pub struct SatellitesInView {
    /// Talker.
    pub talker: Talker,
    /// Satellites in view, as the sender counts them.
    pub satellites_in_view: Option<u8>,
    /// The signal id, as sent.
    pub signal_id: Option<String>,
    /// Every satellite of the group, in the order sent.
    pub satellites: Vec<SatelliteInView>,
}

/// All the waypoints of one RTE route.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// Talker.
    pub talker: Talker,
    /// Complete or working route.
    pub mode: Option<RouteMode>,
    /// The route's identifier.
    pub route_id: Option<WaypointId>,
    /// Every waypoint of the route, in the order sent.
    pub waypoints: Vec<WaypointId>,
}

/// Assembles GSV sentences into the satellites of a whole group.
#[derive(Debug)]
pub struct GsvAssembler {
    inner: Assembler<Gsv>,
}

impl GsvAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits),
        }
    }

    /// Offers one sentence of a group.
    pub fn push(&mut self, now: Duration, sentence: Gsv) -> Assembled<SatellitesInView> {
        let _ = (now, sentence, &mut self.inner);
        Assembled::Pending
    }

    /// Discards the groups that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of groups waiting for their next sentence.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// Assembles RTE sentences into a whole route.
#[derive(Debug)]
pub struct RouteAssembler {
    inner: Assembler<Rte>,
}

impl RouteAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits),
        }
    }

    /// Offers one sentence of a route.
    pub fn push(&mut self, now: Duration, sentence: Rte) -> Assembled<Route> {
        let _ = (now, sentence, &mut self.inner);
        Assembled::Pending
    }

    /// Discards the routes that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of routes waiting for their next sentence.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// The key of a group: talker and sentence type, no sequence id (SPEC-0016).
fn key(talker: &Talker, sentence_type: &str) -> GroupKey {
    GroupKey {
        talker: talker.as_str().to_string(),
        sentence_type: sentence_type.to_string(),
        sequence: None,
    }
}

#[cfg(test)]
mod tests;
