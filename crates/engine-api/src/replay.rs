//! The pace of a replay (SPEC-0238).

/// How a replay is running.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayPace {
    /// How many times as fast as the log was recorded.
    pub speed: f64,
    /// Whether it stands.
    pub paused: bool,
}

/// Why the pace was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayRefused {
    /// The engine is live, not a replay.
    NotAReplay,
    /// The speed is not from 0.1 to 50.
    Speed,
    /// The log has been played to its end.
    Ended,
}

impl std::fmt::Display for ReplayRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotAReplay => "this is not a replay",
            Self::Speed => "a speed is from 0.1 to 50",
            Self::Ended => "the replay has ended",
        })
    }
}

impl std::error::Error for ReplayRefused {}

/// The pace of an engine that replays a log.
pub trait ReplayControl {
    /// How the replay is running; `None` for a live engine.
    fn pace(&self) -> Option<ReplayPace>;

    /// Stops the replay's clock, or lets it run on: while it stands no line is read and nothing
    /// ages.
    ///
    /// # Errors
    ///
    /// When the engine is not a replay, or it is to run on after the end of its log.
    fn set_paused(&self, paused: bool) -> Result<(), ReplayRefused>;

    /// Plays at `speed` times the recorded pace from now.
    ///
    /// # Errors
    ///
    /// When the engine is not a replay, or the speed is not from 0.1 to 50.
    fn set_speed(&self, speed: f64) -> Result<(), ReplayRefused>;
}
