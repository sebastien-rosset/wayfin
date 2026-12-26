//! Keys, values, sources and readings (ADR-0013).

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use geodesy::Position;

use crate::{Basis, Monotonic, StatementOrigin, Valid};

/// A Signal K path such as `navigation.speedOverGround`: dot-separated, non-empty segments of ASCII
/// letters, digits, `_` and `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Path(Arc<str>);

/// Why a [`Path`] was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPath;

impl Path {
    /// Checks and keeps a path.
    pub fn new(text: &str) -> Result<Self, InvalidPath> {
        let valid = !text.is_empty()
            && text.split('.').all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            });
        if valid {
            Ok(Self(Arc::from(text)))
        } else {
            Err(InvalidPath)
        }
    }

    /// The path as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whose data a key is about (ADR-0013: nothing may assume a single boat).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Context {
    /// This vessel.
    SelfVessel,
    /// Another vessel, by identifier (an AIS target, say).
    Other(Arc<str>),
}

/// What a value is about: a vessel and a path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    /// The vessel.
    pub context: Context,
    /// The path.
    pub path: Path,
}

impl Key {
    /// A key from its parts.
    pub fn new(context: Context, path: Path) -> Self {
        Self { context, path }
    }

    /// A key of this vessel.
    pub fn own(path: &str) -> Result<Self, InvalidPath> {
        Ok(Self::new(Context::SelfVessel, Path::new(path)?))
    }
}

/// Who reported a value: a connection or device. Cheap to clone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(Arc<str>);

impl SourceId {
    /// A source from its name.
    pub fn new(name: &str) -> Self {
        Self(Arc::from(name))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A stored value, in SI units.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A number in the SI unit of its path (metres, metres per second, radians, kelvin, pascal...).
    Number(f64),
    /// A position.
    Position(Position),
    /// A word from a fixed list (SPEC-0053), such as the method of a fix.
    Code(Cow<'static, str>),
    /// A date and time that a source sent, in milliseconds since 1970-01-01 UTC, as it was when the
    /// report arrived (SPEC-0068). A reading like any other: the store never uses it as a clock.
    Time(i64),
}

/// How far a value can be trusted, as its source says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Nothing is known against it.
    Good,
    /// A check (plausibility, #120) doubts it. Nothing in this spec sets it; it is stored and returned.
    Suspect,
}

/// Whether a value is recent enough to be shown as live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// Received within the key's timeout.
    Fresh,
    /// Older than the key's timeout: never shown as live.
    Stale,
}

/// A value with where it came from and how old it is at the time of the read.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// The value.
    pub value: Value,
    /// Who reported it.
    pub source: SourceId,
    /// When it arrived.
    pub received: Monotonic,
    /// Its age at the time of the read.
    pub age: Duration,
    /// Fresh or stale at the time of the read.
    pub freshness: Freshness,
    /// Its quality.
    pub quality: Quality,
    /// How it was come by.
    pub basis: Basis,
    /// When its sender says it was true.
    pub valid: Option<Valid>,
    /// Where it comes from.
    pub origin: StatementOrigin,
    /// The group of statements it was one of: those of one message, or worked out together.
    pub observation: u64,
}

/// What a source last said it was doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceHealth {
    /// Its last report was a value.
    Good,
    /// Its last report said it has no valid data.
    NoValidData,
}

/// One source's last word on a key, selected or not. A source that said "no valid data" keeps its
/// earlier reading here, which can still say `Fresh` for a while: look at `health` and `selected`
/// before showing it as a value.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceReading {
    /// The source.
    pub source: SourceId,
    /// Its last value, if it ever sent one.
    pub reading: Option<Reading>,
    /// Whether its last report was a value or "no valid data".
    pub health: SourceHealth,
    /// Whether it is the source the key's value comes from.
    pub selected: bool,
}
