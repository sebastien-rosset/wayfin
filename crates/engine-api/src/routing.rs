//! Routing profiles as a client reads them, and a route checked with one (SPEC-0194). SI units.

use crate::RouteCheck;

/// The dimensions of the boat that a route is for, in metres (ADR-0018).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatDimensions {
    /// The draft.
    pub draft: f64,
    /// The height above the water.
    pub air_draft: f64,
    /// The width.
    pub beam: f64,
}

/// The settings of a routing profile. All in metres; clearances are measured from the hull.
///
/// What each may be is declared once, by the `route` crate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileSettings {
    /// Under the keel.
    pub under_keel: f64,
    /// Above the mast.
    pub overhead: f64,
    /// From land and coastline.
    pub land: f64,
    /// From shoals, dangers and unsurveyed water.
    pub dangers: f64,
    /// From marks with a light.
    pub lit_marks: f64,
    /// From marks without one.
    pub unlit_marks: f64,
    /// From structures in the water.
    pub structures: f64,
}

/// A routing profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutingProfile {
    /// The name of its file, or `standard` for the shipped one.
    pub id: String,
    /// What the crew calls it.
    pub name: String,
    /// Every setting in effect.
    pub settings: ProfileSettings,
    /// The names of the settings that are less safe than those of the shipped Standard profile.
    pub less_safe: Vec<String>,
}

/// A profile in a list: readable, or not.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileEntry {
    /// The name of its file, or `standard`.
    pub id: String,
    /// The profile, or everything that is wrong with its document.
    pub profile: Result<RoutingProfile, Vec<String>>,
}

/// The routing profiles of a data directory, read.
pub trait ProfileRead {
    /// Standard, then the documents in the order of their ids.
    ///
    /// # Errors
    ///
    /// The folder of the profiles cannot be read.
    fn routing_profiles(&self) -> Result<Vec<ProfileEntry>, String>;
}

/// A route checked with a profile.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedRoute {
    /// The profile that gave the margins.
    pub profile: RoutingProfile,
    /// What the chart says of the route at those margins (SPEC-0193).
    pub check: RouteCheck,
}
