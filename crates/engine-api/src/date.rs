//! The engine's own date, and where it is from (SPEC-0153).

/// Where the engine's date is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateSource {
    /// The computer's clock, which the latest satellite time agrees with.
    ComputerChecked,
    /// Satellite time, because the computer's clock differs from it.
    Satellites,
    /// The computer's clock; no satellite time was accepted since the engine started.
    ComputerUnchecked,
    /// Neither: there is no date.
    Unknown,
}

/// The date at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineDate {
    /// Milliseconds since 1970-01-01 UTC; `None` when the source is [`DateSource::Unknown`].
    pub millis: Option<i64>,
    /// Where it is from.
    pub source: DateSource,
    /// How far the computer's clock is ahead of this date, in milliseconds (negative: behind);
    /// `None` when either is missing.
    pub computer_ahead: Option<i64>,
}

impl Default for EngineDate {
    fn default() -> Self {
        Self {
            millis: None,
            source: DateSource::Unknown,
            computer_ahead: None,
        }
    }
}
