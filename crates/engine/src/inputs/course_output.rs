//! What the engine says of the active course to an autopilot (SPEC-0145): from the course, the age of
//! its inputs and the time to sentences that the output guard allows, and the caution when it cannot.
//! Pure: writing is the caller's.

use engine_api::{ActiveCourse, Monotonic};
use ingest::output::{OutputKind, Sentence};
use navcore::alerts::Alerts;
use transport::ConnectionId;

/// The kind of the caution for an output that stopped.
pub const OUTPUT_STOPPED: &str = "output.stopped";

/// A sentence that can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CourseSentence {
    Apb,
    Rmb,
    Xte,
    Bod,
    /// BWR on a rhumb line leg, BWC on a great circle leg.
    Bearing,
    /// WPL.
    Waypoint,
}

/// A sentence to be written, and where.
#[derive(Debug)]
pub struct Ready {
    pub connection: ConnectionId,
    pub kind: OutputKind,
    pub sentence: Sentence,
}

/// The course output of an engine.
#[derive(Debug, Default)]
pub struct CourseOutput {
    ready: Vec<Ready>,
}

impl CourseOutput {
    /// Chooses the connection and the sentences; `None` sends nothing.
    pub fn choose(&mut self, to: Option<(ConnectionId, Vec<CourseSentence>)>) {
        let _ = to;
    }

    /// Does what is due now. `age` is that of the position, `replaying` whether a log is being read.
    pub fn step(
        &mut self,
        course: Option<&ActiveCourse>,
        age: Option<std::time::Duration>,
        replaying: bool,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let _ = (course, age, replaying, alerts, now);
    }

    /// Says that a sentence could not be handed over or written.
    pub fn unsent(&mut self, now: Monotonic) {
        let _ = now;
    }

    /// The sentences since the last call.
    pub fn take(&mut self) -> Vec<Ready> {
        std::mem::take(&mut self.ready)
    }
}

#[cfg(test)]
mod tests;
