//! Every number that a routing profile or a route check takes (ADR-0029): its unit, its limits and
//! what Standard says of it, by day, at night and in each set of margins. Each is declared here once;
//! the profile document and its schema, the shipped profile and the route check read it from here.

use config::document::Field;
use config::{Kind, Literal};

/// The furthest a passage clearance reaches: 2 NM.
const FURTHEST: f64 = 3_704.0;

/// Which way a setting is safer (ADR-0017). The limit on the unsafe side is its floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safer {
    /// More of it is safer, as of a clearance.
    Larger,
    /// Less of it is safer, as of the most wind.
    Smaller,
    /// No margin: neither way is safer.
    Neither,
}

/// The least and the greatest, both taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The least.
    pub min: f64,
    /// The greatest.
    pub max: f64,
}

impl Limits {
    const fn new(min: f64, max: f64) -> Self {
        Self { min, max }
    }

    /// Whether a value is within them.
    #[must_use]
    pub fn holds(self, value: f64) -> bool {
        value >= self.min && value <= self.max
    }
}

/// What a set of margins other than the wanted passage one says of a number.
#[derive(Debug, Clone, Copy)]
pub struct InSet {
    /// What the set takes.
    pub limits: Limits,
    /// Its value in Standard.
    pub standard: f64,
}

impl InSet {
    const fn new(min: f64, max: f64, standard: f64) -> Self {
        Self {
            limits: Limits::new(min, max),
            standard,
        }
    }
}

/// One number, with its unit, limits and values.
#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    /// Its name in a document.
    pub name: &'static str,
    /// Its SI unit; empty for a part or a ratio.
    pub unit: &'static str,
    /// What it takes; on passage, as the wanted value.
    pub limits: Limits,
    /// Its value in Standard, and where a document does not state it; `None` where Standard states
    /// none.
    pub standard: Option<f64>,
    /// Which way is safer.
    pub safer: Safer,
    /// Its value at night in Standard, where that differs from the day's.
    pub night: Option<f64>,
    /// The minimum on passage, for a margin that has one.
    pub minimum: Option<InSet>,
    /// Leaving and arriving, for a margin that differs then.
    pub close_quarters: Option<InSet>,
    /// What it means.
    pub description: &'static str,
}

impl Parameter {
    /// Its value in Standard. Not a number for one that Standard does not state, which no limit
    /// takes.
    #[must_use]
    pub const fn usual(&self) -> f64 {
        match self.standard {
            Some(value) => value,
            None => f64::NAN,
        }
    }

    /// The minimum of Standard; the wanted value for a number that has no minimum of its own.
    #[must_use]
    pub const fn least(&self) -> f64 {
        match self.minimum {
            Some(set) => set.standard,
            None => self.usual(),
        }
    }

    /// The value of Standard leaving and arriving; the wanted value for a number that has none of
    /// its own.
    #[must_use]
    pub const fn close(&self) -> f64 {
        match self.close_quarters {
            Some(set) => set.standard,
            None => self.usual(),
        }
    }

    /// Its field in a document, which takes `limits` and is `default` when not stated.
    const fn field_of(&self, limits: Limits, default: Option<f64>) -> Field {
        Field {
            name: self.name,
            kind: Kind::Number {
                unit: self.unit,
                min: limits.min,
                max: limits.max,
            },
            required: false,
            default: match default {
                Some(value) => Some(Literal::Number(value)),
                None => None,
            },
            description: self.description,
        }
    }

    /// Its field among the wanted values.
    pub(crate) const fn field(&self) -> Field {
        self.field_of(self.limits, self.standard)
    }

    /// Its field in the night table, where nothing stated is not one value.
    pub(crate) const fn night_field(&self) -> Field {
        self.field_of(self.limits, None)
    }

    /// Its field in the table of minima.
    pub(crate) const fn minimum_field(&self) -> Field {
        let limits = match self.minimum {
            Some(set) => set.limits,
            None => self.limits,
        };
        self.field_of(limits, None)
    }

    /// Its field in the table of close quarters.
    pub(crate) const fn close_field(&self) -> Field {
        let limits = match self.close_quarters {
            Some(set) => set.limits,
            None => self.limits,
        };
        self.field_of(limits, None)
    }
}

/// `under_keel`.
pub const UNDER_KEEL: Parameter = Parameter {
    name: "under_keel",
    unit: "m",
    limits: Limits::new(0.1, 50.0),
    standard: Some(0.5),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(0.1, 50.0, 0.3)),
    close_quarters: Some(InSet::new(0.1, 50.0, 0.2)),
    description: "The clearance under the keel.",
};

/// `overhead`.
pub const OVERHEAD: Parameter = Parameter {
    name: "overhead",
    unit: "m",
    limits: Limits::new(0.1, 50.0),
    standard: Some(1.0),
    safer: Safer::Larger,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The clearance above the mast.",
};

/// `land`.
pub const LAND: Parameter = Parameter {
    name: "land",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(50.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(1.0, FURTHEST, 25.0)),
    close_quarters: Some(InSet::new(0.0, FURTHEST, 0.5)),
    description: "The clearance from land and coastline.",
};

/// `dangers`.
pub const DANGERS: Parameter = Parameter {
    name: "dangers",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(50.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(1.0, FURTHEST, 25.0)),
    close_quarters: Some(InSet::new(0.0, FURTHEST, 0.5)),
    description: "The clearance from shoals, dangers and unsurveyed water.",
};

/// `lit_marks`.
pub const LIT_MARKS: Parameter = Parameter {
    name: "lit_marks",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(20.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(1.0, FURTHEST, 10.0)),
    close_quarters: Some(InSet::new(0.0, FURTHEST, 0.5)),
    description: "The clearance from marks with a light.",
};

/// `unlit_marks`.
pub const UNLIT_MARKS: Parameter = Parameter {
    name: "unlit_marks",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(30.0),
    safer: Safer::Larger,
    night: Some(50.0),
    minimum: Some(InSet::new(1.0, FURTHEST, 15.0)),
    close_quarters: Some(InSet::new(0.0, FURTHEST, 0.5)),
    description: "The clearance from marks without a light.",
};

/// `structures`.
pub const STRUCTURES: Parameter = Parameter {
    name: "structures",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(20.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(1.0, FURTHEST, 10.0)),
    close_quarters: Some(InSet::new(0.0, FURTHEST, 0.5)),
    description: "The clearance from structures in the water.",
};

/// `zone_margin`.
pub const ZONE_MARGIN: Parameter = Parameter {
    name: "zone_margin",
    unit: "m",
    limits: Limits::new(50.0, 500.0),
    standard: Some(500.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(50.0, 500.0, 50.0)),
    close_quarters: Some(InSet::new(0.0, 500.0, 0.0)),
    description: "The margin of position of zones of confidence C, D and U.",
};

/// `course_mark`.
pub const COURSE_MARK: Parameter = Parameter {
    name: "course_mark",
    unit: "m",
    limits: Limits::new(1.0, 1852.0),
    standard: Some(100.0),
    safer: Safer::Larger,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The least distance from a position of a race course that is rounded or passed between.",
};

/// `lane_angle`.
pub const LANE_ANGLE: Parameter = Parameter {
    name: "lane_angle",
    unit: "rad",
    limits: Limits::new(5_f64.to_radians(), std::f64::consts::FRAC_PI_4),
    standard: Some(std::f64::consts::FRAC_PI_6),
    safer: Safer::Smaller,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "How far off a traffic lane's direction, or off square to it, a course is not noted.",
};

/// Standard states none: such a cable is in the way (ADR-0020).
pub const CABLE_MARGIN: Parameter = Parameter {
    name: "cable_margin",
    unit: "m",
    limits: Limits::new(0.1, 50.0),
    standard: None,
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "Pass under a cable that charts no safe clearance, keeping this far below its charted one. Not stated: such a cable is in the way.",
};

/// SPEC-0204. A preference and no margin, so it has no safer side.
pub const CHANNEL_PREFERENCE: Parameter = Parameter {
    name: "channel_preference",
    unit: "",
    limits: Limits::new(0.0, 1.0),
    standard: Some(1.0),
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "How much longer a way may be to stay in a dredged channel, as a part of its length: 0 for no preference.",
};

/// `turbulence_detour`.
pub const TURBULENCE_DETOUR: Parameter = Parameter {
    name: "turbulence_detour",
    unit: "",
    limits: Limits::new(0.0, 5.0),
    standard: Some(1.0),
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "How much longer a way may be to keep clear of charted overfalls, tide rips, eddies and breakers, as a part of the length it would run through them: 0 to say nothing of them.",
};

/// `scheme_distance`.
pub const SCHEME_DISTANCE: Parameter = Parameter {
    name: "scheme_distance",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(200.0),
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "How far to keep from a traffic scheme that is avoided.",
};

/// ADR-0020, SPEC-0206: a backstop, long so that it does not get in the way.
pub const SOLVE_TIME_LIMIT: Parameter = Parameter {
    name: "solve_time_limit",
    unit: "s",
    limits: Limits::new(1.0, 600.0),
    standard: Some(600.0),
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The longest a route may be searched for.",
};

/// Only of close quarters, so its limits and value are those of that set.
pub const CLOSE_QUARTERS_LENGTH: Parameter = Parameter {
    name: "length",
    unit: "m",
    limits: Limits::new(50.0, 5_000.0),
    standard: Some(2_000.0),
    safer: Safer::Neither,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The longest way out of a berth or into one.",
};
