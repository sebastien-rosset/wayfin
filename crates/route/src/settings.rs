//! Every number that a routing profile or a route check takes (ADR-0029): its unit, its limits and
//! what Standard says of it, by day, at night and in each set of margins. Each is declared here once;
//! the profile document and its schema, the shipped profile and the route check read it from here.

pub use config::reference::Safer;

use config::document::Field;
use config::reference::Doc;
use config::{Kind, Literal};

/// What a night entry says of itself; the day's entry of the same name says what it changes.
const NIGHT_DETAILS: &str = "The value at night, from when night_begins says, of the setting of the \
    same name. The safer of this and the day's value applies, so a less safe one has no effect.";

/// The furthest a passage clearance reaches: 2 NM.
const FURTHEST: f64 = 3_704.0;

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
    /// What it changes in that set.
    pub details: &'static str,
}

impl InSet {
    const fn new(min: f64, max: f64, standard: f64, details: &'static str) -> Self {
        Self {
            limits: Limits::new(min, max),
            standard,
            details,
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
    /// What it means, in one line.
    pub description: &'static str,
    /// What it is listed under.
    pub topic: &'static str,
    /// What it changes, when, and what a larger or smaller value does.
    pub details: &'static str,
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
    const fn field_of(&self, limits: Limits, default: Option<f64>, usual: Option<f64>) -> Field {
        let doc = Doc::new(self.topic, self.details).safer(self.safer);
        let doc = match usual {
            Some(value) => doc.usual(Literal::Number(value)),
            None => doc.absent("such a cable is in the way"),
        };
        self.as_field(limits, default, doc)
    }

    const fn as_field(&self, limits: Limits, default: Option<f64>, doc: Doc) -> Field {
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
            doc,
        }
    }

    /// Its field among the wanted values.
    pub(crate) const fn field(&self) -> Field {
        self.field_of(self.limits, self.standard, self.standard)
    }

    /// Its field in the night table, where nothing stated is not one value.
    pub(crate) const fn night_field(&self) -> Field {
        let (usual, absent) = match self.night {
            Some(value) => (
                value,
                "the safer of the day's value and Standard's night value",
            ),
            None => (self.usual(), "the day's value"),
        };
        let doc = Doc::new(self.topic, NIGHT_DETAILS)
            .safer(self.safer)
            .usual(Literal::Number(usual))
            .absent(absent);
        self.as_field(self.limits, None, doc)
    }

    /// Its field in the table of minima.
    pub(crate) const fn minimum_field(&self) -> Field {
        let Some(set) = self.minimum else {
            return self.field_of(self.limits, None, self.standard);
        };
        let doc = Doc::new(self.topic, set.details)
            .safer(self.safer)
            .usual(Literal::Number(set.standard))
            .absent("Standard's minimum, or the wanted value where that is lower");
        self.as_field(set.limits, None, doc)
    }

    /// Its field in the table of close quarters.
    pub(crate) const fn close_field(&self) -> Field {
        let Some(set) = self.close_quarters else {
            return self.field_of(self.limits, None, self.standard);
        };
        let doc = Doc::new(self.topic, set.details)
            .safer(self.safer)
            .usual(Literal::Number(set.standard));
        self.as_field(set.limits, None, doc)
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
    minimum: Some(InSet::new(
        0.1,
        50.0,
        0.3,
        "The least water under the keel that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.1,
        50.0,
        0.2,
        "The water under the keel that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance under the keel.",
    topic: "clearances",
    details: "Water this much deeper than the draft is needed; shallower water is in the way. Larger keeps to deeper water and may find no way. minimum.under_keel may not exceed it. At night the safer of the day's and the night's value applies.",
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
    topic: "clearances",
    details: "Bridges and cables must clear the mast by this much. Larger rejects lower ones.",
};

/// `land`.
pub const LAND: Parameter = Parameter {
    name: "land",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(50.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(
        1.0,
        FURTHEST,
        25.0,
        "The least distance from land that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        FURTHEST,
        0.5,
        "The distance from land that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance from land and coastline.",
    topic: "clearances",
    details: "A route keeps this far from land. Larger keeps further off and may close narrow passages. minimum.land may not exceed it. At night the safer of the day's and the night's value applies.",
};

/// `dangers`.
pub const DANGERS: Parameter = Parameter {
    name: "dangers",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(50.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(
        1.0,
        FURTHEST,
        25.0,
        "The least distance from shoals, dangers and unsurveyed water that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        FURTHEST,
        0.5,
        "The distance from shoals, dangers and unsurveyed water that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance from shoals, dangers and unsurveyed water.",
    topic: "clearances",
    details: "A route keeps this far from shoals, rocks, wrecks and unsurveyed water. Larger keeps further off and may close narrow passages. minimum.dangers may not exceed it. At night the safer of the day's and the night's value applies.",
};

/// `lit_marks`.
pub const LIT_MARKS: Parameter = Parameter {
    name: "lit_marks",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(20.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(
        1.0,
        FURTHEST,
        10.0,
        "The least distance from lit marks that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        FURTHEST,
        0.5,
        "The distance from lit marks that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance from marks with a light.",
    topic: "clearances",
    details: "A route keeps this far from buoys and beacons that carry a light. Larger keeps further off. minimum.lit_marks may not exceed it. At night the safer of the day's and the night's value applies.",
};

/// `unlit_marks`.
pub const UNLIT_MARKS: Parameter = Parameter {
    name: "unlit_marks",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(30.0),
    safer: Safer::Larger,
    night: Some(50.0),
    minimum: Some(InSet::new(
        1.0,
        FURTHEST,
        15.0,
        "The least distance from unlit marks that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        FURTHEST,
        0.5,
        "The distance from unlit marks that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance from marks without a light.",
    topic: "clearances",
    details: "A route keeps this far from buoys and beacons without a light, which are hard to see at night. Larger keeps further off. minimum.unlit_marks may not exceed it. At night the safer of the day's and the night's value applies.",
};

/// `structures`.
pub const STRUCTURES: Parameter = Parameter {
    name: "structures",
    unit: "m",
    limits: Limits::new(1.0, FURTHEST),
    standard: Some(20.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(
        1.0,
        FURTHEST,
        10.0,
        "The least distance from structures that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        FURTHEST,
        0.5,
        "The distance from structures that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The clearance from structures in the water.",
    topic: "clearances",
    details: "A route keeps this far from piers, platforms and other structures in the water. Larger keeps further off. minimum.structures may not exceed it. At night the safer of the day's and the night's value applies.",
};

/// `zone_margin`.
pub const ZONE_MARGIN: Parameter = Parameter {
    name: "zone_margin",
    unit: "m",
    limits: Limits::new(50.0, 500.0),
    standard: Some(500.0),
    safer: Safer::Larger,
    night: None,
    minimum: Some(InSet::new(
        50.0,
        500.0,
        50.0,
        "The least margin for uncertain chart positions that a route may use on passage, where the wanted value leaves no way. It may not exceed the wanted value.",
    )),
    close_quarters: Some(InSet::new(
        0.0,
        500.0,
        0.0,
        "The margin for uncertain chart positions that applies when leaving a berth and arriving, for at most close_quarters.length.",
    )),
    description: "The margin of position of zones of confidence C, D and U.",
    topic: "clearances",
    details: "Where the chart's zone of confidence is C, D or U, positions are taken to be this uncertain and the margin is added. Larger is more cautious and may close narrow passages or slow the search. minimum.zone_margin may not exceed it. At night the safer of the day's and the night's value applies.",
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
    topic: "clearances",
    details: "The closest a race course is passed to a mark that is rounded or passed between. Larger keeps further off. A race course is planned with the night value, also by day.",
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
    topic: "traffic",
    details: "A course within this angle of a traffic lane's direction, or of square to it, is not noted. Smaller notes more courses. It applies when traffic_rules is on.",
};

/// Standard states none: such a cable is in the way (ADR-0020).
pub const CABLE_MARGIN: Parameter = Parameter {
    name: "cable_margin",
    unit: "m",
    limits: Limits::new(0.1, 50.0),
    standard: None,
    safer: Safer::Larger,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The clearance kept under a cable that charts no safe clearance.",
    topic: "cables",
    details: "Lets a route pass under a cable that charts no safe clearance, keeping the mast this far below its charted height. Larger rejects more cables. Not stated, such a cable is in the way. The overhead clearance is kept as well. Stating it at all is less safe than Standard.",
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
    description: "How much longer a way may be to stay in a dredged channel.",
    topic: "preferences",
    details: "Lets a route be longer by up to this part of its length to stay in a dredged channel. The part is of the length of the way: 1 allows twice as long. Larger follows channels further out of the way; 0 takes no account of them.",
};

/// `turbulence_detour`.
pub const TURBULENCE_DETOUR: Parameter = Parameter {
    name: "turbulence_detour",
    unit: "",
    limits: Limits::new(0.0, 5.0),
    standard: Some(1.0),
    safer: Safer::Larger,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "How much longer a way may be to keep clear of charted rough water.",
    topic: "preferences",
    details: "Lets a route be longer to keep clear of charted overfalls, tide rips, eddies and breakers. The part is of the length the way would run through them. Larger goes further round them; 0 says nothing of them.",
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
    topic: "traffic",
    details: "How far a route stays from a traffic scheme when avoid_schemes is on; without it, it does nothing.",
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
    topic: "search",
    details: "The search for a route stops after this long. A route found by then is given, marked as cut short; otherwise there is no way. Larger gives long passages a chance to be solved.",
};

/// Only of close quarters, so its limits and value are those of that set.
pub const CLOSE_QUARTERS_LENGTH: Parameter = Parameter {
    name: "length",
    unit: "m",
    limits: Limits::new(50.0, 5_000.0),
    standard: Some(2_000.0),
    safer: Safer::Smaller,
    night: None,
    minimum: None,
    close_quarters: None,
    description: "The longest way out of a berth or into one.",
    topic: "clearances",
    details: "The margins of close_quarters apply for at most this far out of a berth or into one. Longer keeps the tight margins over more of the passage, so shorter is safer.",
};
