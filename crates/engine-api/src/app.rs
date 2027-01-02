//! What an application that embeds the engine gives it (SPEC-0345).

use geodesy::Position;

/// A position from the location API of the application's platform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppFix {
    /// Where.
    pub position: Position,
    /// The speed over the ground, in metres a second, if known.
    pub speed: Option<f64>,
    /// The course over the ground from true north, in radians, if known.
    pub course: Option<f64>,
    /// How long ago it was made, in milliseconds.
    pub age_ms: u64,
}

/// Why a position of the application is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixRefused {
    /// The named part is not one a boat can have.
    Value(&'static str),
    /// It was made too long ago to be where the boat is.
    Old,
    /// The engine replays a log.
    Replay,
    /// The engine has stopped.
    EngineStopped,
}

impl std::fmt::Display for FixRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Value(what) => write!(f, "the {what} is not one of a boat"),
            Self::Old => f.write_str("the position is too old"),
            Self::Replay => f.write_str("the engine replays a log"),
            Self::EngineStopped => f.write_str("the engine has stopped"),
        }
    }
}

impl std::error::Error for FixRefused {}
