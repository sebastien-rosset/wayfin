//! The anchor watch as a client reads it and changes it (SPEC-0106).

use geodesy::Position;

/// The watch that is on.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorWatch {
    /// Where the anchor is.
    pub anchor: Position,
    /// How far from it the position of the boat may be, in metres.
    pub radius: f64,
    /// Who set it.
    pub by: String,
    /// How far the boat is from the anchor, in metres; `None` with no fresh position.
    pub distance: Option<f64>,
}

/// Where the anchor of a new watch was put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// At the position that was given.
    Given,
    /// Ahead of the antenna by its distance from the bow, along the heading.
    Ahead,
    /// At the position of the antenna, for lack of that distance or of a heading.
    AtAntenna,
}

/// Why nothing was done to the watch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorRefused {
    /// The radius is not one that a watch can have.
    Radius,
    /// There is no fresh position to drop the anchor at.
    NoPosition,
    /// There is no watch.
    NotWatching,
    /// The watch cannot be saved, and why.
    NotSaved(String),
    /// The engine no longer runs.
    EngineStopped,
}
