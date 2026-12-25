//! DSC calls (SPEC-0109): from what is received, ended and acknowledged, and the time, to the
//! alerts. Pure.

use std::time::Duration;

use engine_api::{AlertId, Call, Monotonic, NotEnded};

use crate::alerts::Alerts;

/// How long after a call was last heard the same one stays quiet once a person has closed it.
pub const QUIET: Duration = Duration::from_secs(10 * 60);

/// Most calls remembered; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 512;

/// What a connection made of the DSC and DSE sentences.
#[derive(Debug, Clone, PartialEq)]
pub enum CallNews {
    /// A call arrived.
    Received(Call),
    /// Its expansion arrived, with the finer position.
    Expanded(Call),
    /// Its expansion did not come.
    Missing(Call),
}

/// What is remembered of the calls.
#[derive(Debug, Default)]
pub struct DscCalls;

impl DscCalls {
    /// Takes one piece of news.
    pub fn take(&mut self, _news: CallNews, _alerts: &mut Alerts, _at: Monotonic) {}

    /// Ends a distress for a person. `None` when the alert is not one of this producer's.
    pub fn end(
        &mut self,
        _id: AlertId,
        _actor: &str,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Option<Result<(), NotEnded>> {
        None
    }

    /// Ends what was only to be acknowledged, once it is.
    pub fn tick(&mut self, _alerts: &mut Alerts, _now: Monotonic) {}
}

#[cfg(test)]
mod tests;
