//! What a codec tells the engine, whichever protocol it read (ADR-0035, SPEC-0139).

use crate::{Context, Path, Quality, Record, SourceId, Value};

/// How a value was come by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Basis {
    /// A sensor measured it.
    #[default]
    Measured,
    /// Worked out from other measurements.
    Computed,
}

/// When the sender says a statement is true, as much of it as the sender gives. Its claim only: it is
/// never used as a clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Valid {
    /// Days since 1970-01-01.
    pub days: Option<u32>,
    /// Seconds since midnight UTC.
    pub seconds: Option<f64>,
}

impl Valid {
    /// The parts a message carries, or `None` when it carries neither.
    pub fn new(days: Option<u32>, seconds: Option<f64>) -> Option<Self> {
        (days.is_some() || seconds.is_some()).then_some(Self { days, seconds })
    }
}

/// What a statement says of its subject.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// A value of a path.
    Value {
        /// The path.
        path: Path,
        /// The value.
        value: Value,
        /// Its quality.
        quality: Quality,
    },
    /// The source is alive and has no valid data for the path.
    NoValidData {
        /// The path.
        path: Path,
    },
    /// Parts that are only true together.
    Record(Box<Record>),
}

impl Content {
    /// The path it speaks of; a record has none.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Content::Value { path, .. } | Content::NoValidData { path } => Some(path),
            Content::Record(_) => None,
        }
    }
}

/// One thing a source says.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The vessel it is about.
    pub subject: Context,
    /// What it says.
    pub content: Content,
    /// Who says it.
    pub source: SourceId,
    /// How it was come by.
    pub basis: Basis,
    /// When the sender says it is true.
    pub valid: Option<Valid>,
}

/// Where a statement comes from. The engine says it; a codec cannot (ADR-0035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementOrigin {
    /// Read from a connection.
    Input,
    /// Worked out by the engine.
    Engine,
    /// Said by a plugin.
    Plugin,
    /// Said by an AI feature.
    Ai,
    /// Said again from a recording.
    Replay,
}

impl StatementOrigin {
    /// Whether what it says may be the live value of the vessel (SPEC-0142).
    pub fn may_be_live(self) -> bool {
        matches!(self, Self::Input | Self::Engine)
    }
}
