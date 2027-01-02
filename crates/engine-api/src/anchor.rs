//! The anchor watch as a client reads it and changes it (SPEC-0106).

use geodesy::Position;

/// The part of the circle that the boat may be in (SPEC-0347): from the first true bearing from
/// the anchor clockwise to the second, in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnchorSector {
    /// Where it begins.
    pub from: f64,
    /// Where it ends.
    pub to: f64,
}

/// A radius worked out from the rode that is out (SPEC-0347). Lengths in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnchorSuggestion {
    /// The radius to watch with.
    pub radius: f64,
    /// The depth that it was worked out from.
    pub depth: f64,
    /// How far the water is predicted to fall, taken from the depth; 0 with no tide station near.
    pub fall: f64,
    /// The distance from the bow to the antenna that was added, where it is set.
    pub from_bow: Option<f64>,
}

/// The watch that is on.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorWatch {
    /// Where the anchor is.
    pub anchor: Position,
    /// How far from it the position of the boat may be, in metres.
    pub radius: f64,
    /// The sector that it is held to; `None` for the whole circle.
    pub sector: Option<AnchorSector>,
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
    /// The sector is not one that a watch can have.
    Sector,
    /// No depth is given and none is known.
    NoDepth,
    /// The rode is not longer than the depth.
    Rode,
    /// The engine no longer runs.
    EngineStopped,
}
