//! Routing profiles (ADR-0021, SPEC-0194): the settings, each declared once here, the shipped
//! Standard profile, and the reading of a profile document. Pure: no I/O, never panics.

#[cfg(test)]
mod tests;

use config::Kind;
use config::Literal;
use config::document::{DocumentType, Field, Record};
use engine_api::{BoatDimensions, CheckLimits, ProfileSettings, RoutingProfile};

/// The id of the shipped profile.
pub const STANDARD_ID: &str = "standard";

/// Which way a setting is safer (ADR-0017). The limit on the unsafe side is its floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safer {
    /// More of it is safer, as of a clearance.
    Larger,
    /// Less of it is safer, as of the most wind.
    Smaller,
}

/// One setting of a profile.
#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    /// Its name in a document.
    pub name: &'static str,
    /// Its SI unit.
    pub unit: &'static str,
    /// The least.
    pub min: f64,
    /// The greatest.
    pub max: f64,
    /// Its value in Standard, and where a document does not state it.
    pub standard: f64,
    /// Which way is safer.
    pub safer: Safer,
    /// What it means.
    pub description: &'static str,
}

/// Every setting.
pub const PARAMETERS: &[Parameter] = &[];

/// The settings of Standard.
pub const STANDARD: ProfileSettings = ProfileSettings {
    under_keel: 0.0,
    overhead: 0.0,
    land: 0.0,
    dangers: 0.0,
    lit_marks: 0.0,
    unlit_marks: 0.0,
    structures: 0.0,
};

/// What a profile document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "routing profile",
    fields: &[],
    tables: &[],
};

fn values(_: &ProfileSettings) -> [f64; 7] {
    [0.0; 7]
}

fn less(_: Safer, _: f64, _: f64) -> bool {
    false
}

/// Whether a text is the id of a profile.
#[must_use]
pub fn is_id(_: &str) -> bool {
    false
}

/// The shipped profile.
#[must_use]
pub fn standard() -> RoutingProfile {
    RoutingProfile {
        id: String::new(),
        name: String::new(),
        settings: STANDARD,
        less_safe: Vec::new(),
    }
}

/// The profile that the document of this id describes, or everything that is wrong with it.
///
/// # Errors
///
/// Each fault, as `field: why`.
pub fn read(_: &str, _: &str) -> Result<RoutingProfile, Vec<String>> {
    Err(Vec::new())
}

/// The limits of a route check: the boat's dimensions and the profile's margins.
#[must_use]
pub fn limits(_: &BoatDimensions, _: &ProfileSettings) -> CheckLimits {
    CheckLimits {
        draft: 0.0,
        under_keel: 0.0,
        air_draft: 0.0,
        overhead: 0.0,
        beam: 0.0,
        land: 0.0,
        dangers: 0.0,
        lit_marks: 0.0,
        unlit_marks: 0.0,
        structures: 0.0,
    }
}
