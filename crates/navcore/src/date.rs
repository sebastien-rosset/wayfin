//! Which date the engine uses: the computer's clock, or satellite time where the two differ
//! (SPEC-0153). It has no clock of its own: every time is passed in.

use engine_api::{EngineDate, Monotonic};

/// Keeps the engine's date.
#[derive(Debug, Default)]
pub struct DateKeeper {}

impl DateKeeper {
    /// Dates before `built`, the time the app was compiled, are impossible. All times of this type
    /// are milliseconds since 1970-01-01 UTC.
    pub fn new(built: i64) -> Self {
        let _ = built;
        Self {}
    }

    /// Takes the time a satellite receiver on a live connection said at `at`, when the computer's
    /// clock showed `computer`. `zda` marks a time that cannot say that the receiver has no fix.
    pub fn report(
        &mut self,
        connection: usize,
        zda: bool,
        satellite: i64,
        at: Monotonic,
        computer: Option<i64>,
    ) {
        let _ = (connection, zda, satellite, at, computer);
    }

    /// The date at `now`, when the computer's clock shows `computer`.
    pub fn date(&self, now: Monotonic, computer: Option<i64>) -> EngineDate {
        let _ = (now, computer);
        EngineDate::default()
    }
}

#[cfg(test)]
mod tests;
