//! The check of a route against the chart (SPEC-0193). SI units, WGS84.

use geodesy::{Distance, Position};

use crate::{ChartCell, ChartClass, ChartValue, LegMethod};

/// The most points of a line that is checked.
pub const MAX_CHECK_POINTS: usize = 10_000;

/// The longest line that is checked, in metres: 10,000 NM.
pub const MAX_CHECK_METRES: f64 = 18_520_000.0;

/// The most findings of one check.
pub const MAX_FINDINGS: usize = 1_000;

/// The margins that a leg is judged by (ADR-0020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegSet {
    /// On passage: nothing nearer than the minimum, and a warning where a wanted value is not kept.
    Passage,
    /// Where no way keeps the minimum: nearer than it, with warnings.
    BelowMinimum,
    /// Leaving or arriving, within the length of close quarters of an end of the line; a leg
    /// farther away is judged as on passage.
    CloseQuarters,
}

/// A point of a line to check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckPoint {
    /// Where it is.
    pub position: Position,
    /// The path of the leg that ends here. The first point's is not used.
    pub method: LegMethod,
    /// The set of the leg that ends here; `None` for a leg to be judged at the wanted values, as
    /// one drawn by hand. The first point's is not used.
    pub set: Option<LegSet>,
}

/// What the boat needs. Clearances are measured from the hull. All in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckLimits {
    /// The draft: above 0 to 30.
    pub draft: f64,
    /// The clearance under the keel: 0.1 to 50.
    pub under_keel: f64,
    /// The height above the water: above 0 to 100.
    pub air_draft: f64,
    /// The clearance above the mast: 0.1 to 50.
    pub overhead: f64,
    /// The width of the boat: above 0 to 40.
    pub beam: f64,
    /// From land and coastline: 1 to 3,704.
    pub land: f64,
    /// From shoals, dangers and unsurveyed water: 1 to 3,704.
    pub dangers: f64,
    /// From marks with a light: 1 to 3,704.
    pub lit_marks: f64,
    /// From marks without one: 1 to 3,704.
    pub unlit_marks: f64,
    /// From structures in the water: 1 to 3,704.
    pub structures: f64,
    /// The margin of position of zones of confidence C, D and U, in metres: 50 to 500.
    pub zone_margin: f64,
    /// How far off a lane's direction, or off square to it, a course is not noted, in radians:
    /// 5° to 45°.
    pub lane_angle: f64,
    /// Where a cable charts no safe clearance, the margin below its charted one at which it is
    /// passed under, if at all: 0.1 to 50.
    pub cable_margin: Option<f64>,
    /// Whether lanes, separation zones and channel sides are heeded at all (ADR-0042). Off,
    /// nothing is said of them.
    pub traffic_rules: bool,
    /// Whether to keep out of fairways where there is water outside (SPEC-0205).
    pub avoid_ship_channels: bool,
    /// The distance to keep from a traffic scheme that is not used; `None` not to keep from any.
    pub scheme_distance: Option<f64>,
    /// How much longer a way may be to keep clear of charted water turbulence (SPEC-0230): 0 to 5.
    /// Turbulence never bars; with 0 neither a route nor a check looks at it.
    pub turbulence_detour: f64,
}

/// What a finding is about. Depths and heights are in metres.
#[derive(Debug, Clone, PartialEq)]
pub enum FindingKind {
    /// Land or coastline is within the clearance.
    Land,
    /// Water shallower than the boat needs is within the clearance.
    Shallow {
        /// The charted depth; negative dries.
        depth: f64,
    },
    /// Too shallow only if the chart sounds from a datum as far above the tide's as the water
    /// can be told to fall below mean sea level (SPEC-0346). It does not block.
    ShallowOnDatum {
        /// The charted depth.
        depth: f64,
    },
    /// Something of no known depth is within the clearance, or covered water states none.
    UnknownDepth,
    /// A dredged area that charts no depth is under the hull: the check reads the depth taken for
    /// it from the areas beside it (SPEC-0204).
    DredgedDepthTaken {
        /// The depth taken; negative dries.
        depth: f64,
    },
    /// Unsurveyed water is within the clearance.
    Unsurveyed,
    /// A structure is within the clearance.
    Structure,
    /// A mark is within the clearance.
    Mark,
    /// Something overhead is lower than the boat needs, or its height is not known.
    OverheadTooLow {
        /// The charted clearance.
        clearance: Option<f64>,
    },
    /// A pass under something high enough.
    PassUnder {
        /// The charted clearance.
        clearance: f64,
        /// The datum it is above, as a `VERDAT` code.
        datum: ChartValue<u8>,
    },
    /// A pass under a cable on its charted clearance, which is not a safe one: the routing
    /// profile opted in to it.
    PassUnderCharted {
        /// The charted clearance.
        clearance: f64,
        /// The datum it is above, as a `VERDAT` code.
        datum: ChartValue<u8>,
    },
    /// An area that may not be entered.
    EntryProhibited,
    /// An area to take care in, or whose entry is restricted.
    Restricted,
    /// A traffic lane taken against its direction.
    AgainstLane,
    /// A traffic lane crossed or followed at an angle that is neither, or of no known direction.
    LaneAngle,
    /// A traffic separation zone or line is entered.
    TrafficZone,
    /// A lateral mark is passed on the side away from its buoyed channel (SPEC-0205).
    OutsideChannel,
    /// A fairway is used or crossed: keep out of the way of vessels that can use only the channel
    /// (Rule 9, SPEC-0205).
    InFairway,
    /// A leg runs along a fairway on the port side of its middle line (Rule 9, SPEC-0205).
    PortSideOfFairway,
    /// A leg comes within the profile's distance of a traffic scheme that it is to keep clear
    /// of (Rule 10, SPEC-0205).
    NearScheme,
    /// Charted water turbulence is within 500 m (SPEC-0230).
    Turbulence {
        /// The `CATWAT` code: 1 breakers, 2 eddies, 3 overfalls, 4 tide rips, 5 bombora; none
        /// where the chart states none.
        category: Option<u8>,
    },
    /// Water that no chart covers.
    NoCoverage,
    /// Hazards near the leg, with no chart detailed enough to show all of them.
    CoarseChart,
    /// A chart of zone of confidence C, D or unassessed, or of none, is near the leg.
    LowQuality,
}

impl FindingKind {
    /// Whether a route with such a finding is not clear.
    #[must_use]
    pub const fn blocks(&self) -> bool {
        matches!(
            self,
            Self::Land
                | Self::Shallow { .. }
                | Self::UnknownDepth
                | Self::Unsurveyed
                | Self::Structure
                | Self::Mark
                | Self::OverheadTooLow { .. }
                | Self::EntryProhibited
                | Self::AgainstLane
                | Self::NoCoverage
                | Self::CoarseChart
        )
    }
}

/// One thing the check found.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// The leg, from 0: the one from point `leg` to the next.
    pub leg: usize,
    /// What it is.
    pub kind: FindingKind,
    /// The place on the leg nearest to it.
    pub position: Position,
    /// How far along the leg that place is.
    pub along: Distance,
    /// How far from the track the thing is; 0 where the track crosses it.
    pub distance: Distance,
    /// The cell it is charted in.
    pub cell: Option<String>,
    /// Where the feature is among those of its cell, from 0.
    pub place: Option<usize>,
    /// What the feature is.
    pub class: Option<ChartClass>,
    /// Whether it is found only because the margins of data quality were added.
    pub from_data_quality: bool,
}

/// The answer to a check.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteCheck {
    /// The findings, those that block first, then in order along the line.
    pub findings: Vec<Finding>,
    /// Whether there were more than [`MAX_FINDINGS`].
    pub truncated: bool,
    /// Whether no finding, given or left out, blocks.
    pub clear: bool,
    /// The cells the findings and coverage rest on.
    pub cells: Vec<ChartCell>,
}
